//! 常駐ツールの通知領域版。ウィンドウを出さずに動く。
//!
//! インストーラ用の引数がある。結果は終了コードで返し、画面には何も出さない。
//! - `--quit`: 動いているものを終わらせる。0: 終わらせた、1: 失敗、2: 動いていない
//! - `--uninstall`: `--quit` に加えて、自動起動の登録も消す

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => tray::run(),
        ["--quit"] => return tray::quit().into(),
        ["--uninstall"] => return tray::uninstall().into(),
        _ => Err(format!("不明な引数です: {}", args.join(" "))),
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            tray::show_error(&e);
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("まだ Windows にしか対応していません");
    std::process::ExitCode::FAILURE
}

#[cfg(windows)]
mod tray {
    use gearstow_agent::autostart::{self, State};
    use gearstow_agent::config::{self, Config};
    use gearstow_agent::service::{self, Control, Status};
    use gearstow_agent::stop;
    use std::io::ErrorKind;
    use std::path::PathBuf;
    use std::ptr::{null, null_mut};
    use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
    use windows_sys::Win32::Foundation::{
        CloseHandle, HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIIF_WARNING, NIM_ADD,
        NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
        Shell_NotifyIconW, ShellExecuteW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, FindWindowW, GetMessageW, GetSystemMetrics, GetWindowThreadProcessId,
        HICON, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR, LoadIconW, LoadImageW, MB_ICONERROR,
        MB_OK, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, MessageBoxW, PostMessageW,
        PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON,
        SW_SHOWNORMAL, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_RIGHTBUTTON, TrackPopupMenu,
        TranslateMessage, WM_APP, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_ENDSESSION,
        WM_NULL, WNDCLASSW,
    };

    const CLASS: &str = "GearStowTray";
    const ICON_ID: u32 = 1;
    /// アイコンの操作の知らせ。
    const WM_ICON: u32 = WM_APP + 1;
    /// 状態が変わった。
    const WM_STATUS: u32 = WM_APP + 2;
    /// 常駐の本体が終わった。
    const WM_FINISHED: u32 = WM_APP + 3;
    /// キーボードでアイコンを選んだとき (NIN_SELECT | NINF_KEY)。
    const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

    const MENU_PAUSE: usize = 1;
    const MENU_EDIT: usize = 2;
    const MENU_RELOAD: usize = 3;
    const MENU_AUTOSTART: usize = 4;
    const MENU_QUIT: usize = 5;

    /// 休止中のマウスが動かされるのを待つ時間より長くする。
    const QUIT_TIMEOUT_MS: u32 = 30_000;

    /// メニューの表示中にもウィンドウの処理が呼ばれるので、長く借りるものは置かない。
    struct App {
        control: Control,
        status: Mutex<Status>,
        path: PathBuf,
        exe: PathBuf,
        /// エクスプローラーが起動し直したときの知らせ。
        taskbar_created: u32,
    }

    static APP: OnceLock<App> = OnceLock::new();

    impl App {
        fn status(&self) -> MutexGuard<'_, Status> {
            self.status.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// 長すぎる文字列は切り、必ず 0 で終わらせる。
    fn copy(to: &mut [u16], text: &str) {
        let room = to.len() - 1;
        let mut used = 0;
        for c in text.chars().take_while(|c| {
            used += c.len_utf16();
            used <= room
        }) {
            let at = to.iter().position(|u| *u == 0).unwrap_or(room);
            c.encode_utf16(&mut to[at..]);
        }
    }

    pub fn show_error(message: &str) {
        let (text, title) = (wide(message), wide("GearStow"));
        // SAFETY: どちらの文字列も 0 で終わる
        unsafe {
            MessageBoxW(
                null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            )
        };
    }

    pub fn run() -> Result<(), String> {
        let path = config::default_path().ok_or("設定ファイルの場所が分かりません")?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let _instance = service::single_instance()?;

        let created = match Config::create_sample(&path) {
            Ok(()) => true,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => false,
            Err(e) => return Err(format!("{} を作れません: {e}", path.display())),
        };
        let loaded = Config::load(&path);
        let notice = match &loaded {
            Err(e) => Some((NIIF_WARNING, e.clone())),
            Ok(_) if created => Some((
                NIIF_INFO,
                "見本の設定で始めました。アイコンのメニューから変えられます".to_owned(),
            )),
            Ok(_) => None,
        };

        // SAFETY: どの呼び出しにも、0 で終わる文字列と有効なハンドルだけを渡している
        let window = unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            APP.get_or_init(|| App {
                control: Control::new(loaded.ok()),
                status: Mutex::new(Status::Disconnected),
                path,
                exe,
                taskbar_created: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            });
            let class = wide(CLASS);
            let instance = GetModuleHandleW(null());
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..Default::default()
            });
            // 表示しない普通のウィンドウ。メッセージ専用のウィンドウには、
            // エクスプローラーの再起動やサインアウトの知らせが届かない
            CreateWindowExW(
                0,
                class.as_ptr(),
                wide("GearStow").as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        if window.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        add_icon(window);
        if let Some((kind, text)) = notice {
            balloon(window, kind, &text);
        }

        let app = app();
        let handle = window as usize;
        let worker = std::thread::spawn(move || {
            // 途中で落ちても、アイコンだけが残らないようにする
            let _finished = Finished(handle);
            service::serve(&app.control, &|status| {
                *app.status() = status.clone();
                post(handle, WM_STATUS);
            })
        });
        // SAFETY: message はこの関数の中だけで使う
        unsafe {
            let mut message = MSG::default();
            while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        worker
            .join()
            .unwrap_or_else(|_| Err("内部エラーで止まりました".into()))
    }

    /// 動いている常駐ツールを終わらせ、マウスが元に戻るのを待つ。
    pub fn quit() -> u8 {
        const STOPPED: u8 = 0;
        const FAILED: u8 = 1;
        const NOT_RUNNING: u8 = 2;
        // SAFETY: 文字列は 0 で終わり、開いたハンドルは最後に閉じる
        unsafe {
            let window = FindWindowW(wide(CLASS).as_ptr(), null());
            if window.is_null() {
                return NOT_RUNNING;
            }
            let mut id = 0;
            GetWindowThreadProcessId(window, &mut id);
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, id);
            if process.is_null() {
                return FAILED;
            }
            PostMessageW(window, WM_CLOSE, 0, 0);
            let result = WaitForSingleObject(process, QUIT_TIMEOUT_MS);
            CloseHandle(process);
            if result == WAIT_OBJECT_0 {
                STOPPED
            } else {
                FAILED
            }
        }
    }

    pub fn uninstall() -> u8 {
        // 別の場所にある常駐ツールの登録は残す
        if let Ok(exe) = std::env::current_exe()
            && autostart::state(&exe) != State::Off
        {
            let _ = autostart::disable();
        }
        quit()
    }

    struct Finished(usize);

    impl Drop for Finished {
        fn drop(&mut self) {
            stop::finish();
            post(self.0, WM_FINISHED);
        }
    }

    fn post(window: usize, message: u32) {
        // SAFETY: ウィンドウがもう無ければ失敗するだけ
        unsafe { PostMessageW(window as HWND, message, 0, 0) };
    }

    fn app() -> &'static App {
        APP.get().expect("ウィンドウより先に作る")
    }

    unsafe extern "system" fn window_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_ICON => {
                let event = lparam as u32 & 0xffff;
                if matches!(event, WM_CONTEXTMENU | NIN_SELECT | NIN_KEYSELECT) {
                    // 画面の左や上のモニターでは負になる
                    let x = (wparam & 0xffff) as i16;
                    let y = (wparam >> 16 & 0xffff) as i16;
                    show_menu(window, x.into(), y.into());
                }
            }
            WM_COMMAND => choose(window, wparam & 0xffff),
            WM_STATUS => {
                let status = app().status().clone();
                notify(NIM_MODIFY, &icon_data(window));
                if status == Status::NeedsMotion {
                    balloon(window, NIIF_INFO, &status.to_string());
                }
            }
            // 閉じる合図でも、マウスを元に戻してから終わる
            WM_CLOSE => stop::request(),
            WM_FINISHED => {
                // SAFETY: このスレッドが作ったウィンドウ
                unsafe { DestroyWindow(window) };
            }
            // サインアウトやシャットダウン。戻ると終了させられるので、ここで待つ
            WM_ENDSESSION if wparam != 0 => {
                stop::request();
                stop::wait_until_finished();
            }
            WM_DESTROY => {
                notify(NIM_DELETE, &icon_data(window));
                // SAFETY: 引数は終了コードだけ
                unsafe { PostQuitMessage(0) };
            }
            _ if message == app().taskbar_created => add_icon(window),
            // SAFETY: 受け取ったものをそのまま渡す
            _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
        }
        0
    }

    fn icon() -> HICON {
        static ICON: OnceLock<usize> = OnceLock::new();
        // SAFETY: 1 番はビルド時に埋め込んだアイコン。無ければ標準のものを使う
        *ICON.get_or_init(|| unsafe {
            let own = LoadImageW(
                GetModuleHandleW(null()),
                ICON_ID as usize as *const u16,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_DEFAULTCOLOR,
            );
            if own.is_null() {
                LoadIconW(null_mut(), IDI_APPLICATION) as usize
            } else {
                own as usize
            }
        }) as HICON
    }

    fn icon_data(window: HWND) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: ICON_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_ICON,
            hIcon: icon(),
            ..Default::default()
        };
        copy(&mut data.szTip, &format!("GearStow: {}", app().status()));
        data
    }

    fn notify(message: u32, data: &NOTIFYICONDATAW) -> bool {
        // SAFETY: data は大きさを正しく入れた構造体
        unsafe { Shell_NotifyIconW(message, data) != 0 }
    }

    /// サインイン直後はまだ置けないことがある。そのときは TaskbarCreated で置く。
    fn add_icon(window: HWND) {
        let mut data = icon_data(window);
        if notify(NIM_ADD, &data) {
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            notify(NIM_SETVERSION, &data);
        }
    }

    fn balloon(window: HWND, kind: u32, text: &str) {
        let mut data = icon_data(window);
        data.uFlags |= NIF_INFO;
        data.dwInfoFlags = kind;
        copy(&mut data.szInfoTitle, "GearStow");
        copy(&mut data.szInfo, text);
        notify(NIM_MODIFY, &data);
    }

    fn show_menu(window: HWND, x: i32, y: i32) {
        let app = app();
        let checked = |on| if on { MF_CHECKED } else { 0 };
        let autostart = autostart::state(&app.exe) == State::On;
        let status = app.status().to_string();
        let items = [
            (MF_GRAYED, 0, status.as_str()),
            (MF_SEPARATOR, 0, ""),
            (checked(app.control.is_paused()), MENU_PAUSE, "一時停止"),
            (0, MENU_EDIT, "設定ファイルを開く"),
            (0, MENU_RELOAD, "設定を読み直す"),
            (
                checked(autostart),
                MENU_AUTOSTART,
                "サインイン時に自動で始める",
            ),
            (MF_SEPARATOR, 0, ""),
            (0, MENU_QUIT, "終了"),
        ];
        // SAFETY: 作ったメニューは最後に消す。文字列は AppendMenuW が写し取る
        unsafe {
            let menu = CreatePopupMenu();
            for (flags, id, text) in items {
                AppendMenuW(menu, MF_STRING | flags, id, wide(text).as_ptr());
            }
            // 前面にしておかないと、外側を押してもメニューが閉じない
            SetForegroundWindow(window);
            TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                x,
                y,
                0,
                window,
                null(),
            );
            PostMessageW(window, WM_NULL, 0, 0);
            DestroyMenu(menu);
        }
    }

    fn choose(window: HWND, item: usize) {
        let app = app();
        let result = match item {
            MENU_PAUSE => {
                app.control.set_paused(!app.control.is_paused());
                Ok(None)
            }
            MENU_EDIT => edit(app).map(|()| None),
            MENU_RELOAD => Config::load(&app.path).map(|config| {
                app.control.set_config(config);
                Some("設定を読み直しました")
            }),
            MENU_AUTOSTART => toggle_autostart(app),
            MENU_QUIT => {
                stop::request();
                Ok(None)
            }
            _ => Ok(None),
        };
        match result {
            Ok(None) => {}
            Ok(Some(text)) => balloon(window, NIIF_INFO, text),
            Err(e) => balloon(window, NIIF_WARNING, &e),
        }
    }

    /// `.json` に関連付けたアプリは編集に向かないことがあるので、メモ帳で開く。
    fn edit(app: &App) -> Result<(), String> {
        let file = format!("\"{}\"", app.path.display());
        // SAFETY: どの文字列も 0 で終わる
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                wide("open").as_ptr(),
                wide("notepad.exe").as_ptr(),
                wide(&file).as_ptr(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        // 32 以下は失敗
        if result as usize > 32 {
            Ok(())
        } else {
            Err(format!("{} を開けませんでした", app.path.display()))
        }
    }

    fn toggle_autostart(app: &App) -> Result<Option<&'static str>, String> {
        let failed = |e| format!("自動起動の設定を変えられませんでした: {e}");
        if autostart::state(&app.exe) == State::On {
            autostart::disable().map_err(failed)?;
            return Ok(Some("自動起動をやめました"));
        }
        autostart::enable(&app.exe).map_err(failed)?;
        match autostart::state(&app.exe) {
            State::On => Ok(Some("次のサインインから自動で始まります")),
            _ => Err("Windows の設定で自動起動が止められています。\
                      設定の「アプリ > スタートアップ」で GearStow をオンにしてください"
                .into()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::copy;

        #[test]
        fn copies_and_truncates() {
            let mut buffer = [0u16; 5];
            copy(&mut buffer, "あb");
            assert_eq!(buffer, [0x3042, 0x62, 0, 0, 0]);
            // 2 単位の文字を途中で切らない
            let mut buffer = [0u16; 5];
            copy(&mut buffer, "abc😀");
            assert_eq!(buffer, [0x61, 0x62, 0x63, 0, 0]);
            let mut buffer = [0u16; 5];
            copy(&mut buffer, "abcdef");
            assert_eq!(buffer, [0x61, 0x62, 0x63, 0x64, 0]);
        }
    }
}
