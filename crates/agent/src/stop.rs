//! 終了の合図。
//!
//! ウィンドウを閉じる、サインアウトするといった場合も、マウスを元に戻し
//! 終えるまで Windows を待たせる。

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static REQUESTED: AtomicBool = AtomicBool::new(false);
static FINISHED: AtomicBool = AtomicBool::new(false);

pub fn request() {
    REQUESTED.store(true, Ordering::SeqCst);
}

pub fn requested() -> bool {
    REQUESTED.load(Ordering::SeqCst)
}

/// 片付けが済んだことを知らせる。
pub fn finish() {
    FINISHED.store(true, Ordering::SeqCst);
}

/// 片付けが済むのを待つ。Windows が終了を待つのは 5 秒ほどなので、それより短い。
pub fn wait_until_finished() {
    for _ in 0..90 {
        if FINISHED.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Ctrl+C やウィンドウを閉じる操作を、終了の合図として受け取る。
#[cfg(windows)]
pub fn listen() -> std::io::Result<()> {
    use windows_sys::Win32::System::Console::{
        CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler,
    };
    use windows_sys::core::BOOL;

    unsafe extern "system" fn handler(event: u32) -> BOOL {
        request();
        if !matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT) {
            // 戻るとすぐ終了させられる
            wait_until_finished();
        }
        1
    }

    // Ctrl+C を無視する設定は、起動元から引き継がれることがあるので解除する。
    // SAFETY: handler は静的な関数で、触るのはアトミック変数だけ
    let failed = unsafe {
        SetConsoleCtrlHandler(None, 0) == 0 || SetConsoleCtrlHandler(Some(handler), 1) == 0
    };
    if failed {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn listen() -> std::io::Result<()> {
    Ok(())
}
