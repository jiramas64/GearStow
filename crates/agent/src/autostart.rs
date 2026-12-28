//! サインイン時の自動起動。この利用者の設定だけを変えるので、管理者権限は要らない。

#[cfg(any(windows, test))]
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Off,
    On,
    /// 登録はあるが、Windows の設定やタスクマネージャーで止められている。
    Blocked,
}

#[cfg(any(windows, test))]
fn command_line(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

/// `StartupApproved` の値。先頭が奇数なら、利用者が止めている。
#[cfg(any(windows, test))]
fn is_blocked(approved: Option<&[u8]>) -> bool {
    approved
        .and_then(|v| v.first())
        .is_some_and(|flag| flag & 1 != 0)
}

#[cfg(windows)]
mod system {
    use super::{State, command_line, is_blocked};
    use crate::wide;
    use std::io;
    use std::path::Path;
    use std::ptr::{null_mut, slice_from_raw_parts};
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_ANY, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    };

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const NAME: &str = "GearStow";

    /// `exe` がサインイン時に始まるか。別の場所にある exe の登録は「オフ」と見なす。
    pub fn state(exe: &Path) -> State {
        state_of(NAME, exe)
    }

    pub fn enable(exe: &Path) -> io::Result<()> {
        enable_as(NAME, exe)
    }

    pub fn disable() -> io::Result<()> {
        disable_as(NAME)
    }

    pub(super) fn state_of(name: &str, exe: &Path) -> State {
        let registered = read(RUN, name).is_some_and(|bytes| {
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes(*b))
                .take_while(|u| *u != 0)
                .collect();
            String::from_utf16_lossy(&units).eq_ignore_ascii_case(&command_line(exe))
        });
        match (registered, is_blocked(read(APPROVED, name).as_deref())) {
            (false, _) => State::Off,
            (true, false) => State::On,
            (true, true) => State::Blocked,
        }
    }

    pub(super) fn enable_as(name: &str, exe: &Path) -> io::Result<()> {
        let value = wide(&command_line(exe));
        // SAFETY: どの文字列も 0 で終わり、大きさは値の実際のバイト数
        check(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(RUN).as_ptr(),
                wide(name).as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                size_of_val(&value[..]) as u32,
            )
        })
    }

    pub(super) fn disable_as(name: &str) -> io::Result<()> {
        // SAFETY: どの文字列も 0 で終わる
        match unsafe {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide(name).as_ptr())
        } {
            ERROR_FILE_NOT_FOUND => Ok(()),
            code => check(code),
        }
    }

    fn check(code: u32) -> io::Result<()> {
        match code {
            ERROR_SUCCESS => Ok(()),
            code => Err(io::Error::from_raw_os_error(code as i32)),
        }
    }

    fn read(key: &str, name: &str) -> Option<Vec<u8>> {
        let mut buffer = [0u16; 2048];
        let mut size = size_of_val(&buffer) as u32;
        // SAFETY: buffer は size バイトあり、書き込まれた大きさが size に入る
        let code = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                RRF_RT_ANY,
                null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        // SAFETY: 成功したときの size は buffer の大きさを超えない
        (code == ERROR_SUCCESS)
            .then(|| unsafe { &*slice_from_raw_parts(buffer.as_ptr().cast(), size as usize) })
            .map(<[u8]>::to_vec)
    }
}

#[cfg(not(windows))]
mod system {
    use super::State;
    use std::io;
    use std::path::Path;

    pub fn state(_: &Path) -> State {
        State::Off
    }

    pub fn enable(_: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn disable() -> io::Result<()> {
        Ok(())
    }
}

pub use system::{disable, enable, state};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_the_path() {
        let line = command_line(Path::new("C:/Program Files/a.exe"));
        assert_eq!(line, "\"C:/Program Files/a.exe\"");
    }

    #[test]
    fn respects_the_task_manager() {
        assert!(!is_blocked(None));
        assert!(!is_blocked(Some(&[2, 0, 0, 0])));
        assert!(is_blocked(Some(&[3, 0, 0, 0, 1])));
    }

    /// 本物とは別の名前で、実際に登録して消す。
    #[cfg(windows)]
    #[test]
    fn registers_and_unregisters() {
        let name = format!("GearStow-test-{}", std::process::id());
        // 存在しない exe なので、途中で止まって残っても何も始まらない
        let exe = Path::new(r"C:\gearstow-test\日本語 path\none.exe");
        assert_eq!(system::state_of(&name, exe), State::Off);
        system::enable_as(&name, exe).unwrap();
        let on = system::state_of(&name, exe);
        let other = system::state_of(&name, Path::new(r"C:\other.exe"));
        system::disable_as(&name).unwrap();
        assert_eq!((on, other), (State::On, State::Off));
        assert_eq!(system::state_of(&name, exe), State::Off);
        system::disable_as(&name).unwrap();
    }
}
