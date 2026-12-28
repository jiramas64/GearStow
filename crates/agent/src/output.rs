//! 動作をキーボードやマウスの入力として送る。
//!
//! キーは配列によらない「場所」の番号 (スキャンコード) で送るので、本物の
//! キーボードと同じく、Windows の配列設定に従った文字になる。

use crate::engine::Output;
use gearstow_core::{Action, Click};

/// スキャンコードの前に 0xe0 が付くキー。
const EXTENDED: u16 = 0xe000;

/// HID の番号からスキャンコード (セット 1)。
#[rustfmt::skip]
const LETTERS_TO_SLASH: [u16; 0x35] = [
    // a〜z
    0x1e, 0x30, 0x2e, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32,
    0x31, 0x18, 0x19, 0x10, 0x13, 0x1f, 0x14, 0x16, 0x2f, 0x11, 0x2d, 0x15, 0x2c,
    // 1〜9、0
    0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b,
    // enter esc backspace tab space - = [ ] \ (非 US の #) ; ' ` , . /
    0x1c, 0x01, 0x0e, 0x0f, 0x39, 0x0c, 0x0d, 0x1a, 0x1b, 0x2b, 0x2b, 0x27, 0x28,
    0x29, 0x33, 0x34, 0x35,
];

fn scan_code(usage: u8) -> Option<u16> {
    Some(match usage {
        0x04..=0x38 => LETTERS_TO_SLASH[usize::from(usage - 0x04)],
        0x39 => 0x3a,                                  // capslock
        0x3a..=0x43 => 0x3b + u16::from(usage - 0x3a), // f1〜f10
        0x44 => 0x57,
        0x45 => 0x58,
        0x46 => EXTENDED | 0x37, // printscreen
        0x47 => 0x46,            // scrolllock
        0x49 => EXTENDED | 0x52, // insert
        0x4a => EXTENDED | 0x47,
        0x4b => EXTENDED | 0x49,
        0x4c => EXTENDED | 0x53,
        0x4d => EXTENDED | 0x4f,
        0x4e => EXTENDED | 0x51,
        0x4f => EXTENDED | 0x4d, // 右、左、下、上
        0x50 => EXTENDED | 0x4b,
        0x51 => EXTENDED | 0x50,
        0x52 => EXTENDED | 0x48,
        0x64 => 0x56,                                  // 非 US の \
        0x65 => EXTENDED | 0x5d,                       // menu
        0x68..=0x72 => 0x64 + u16::from(usage - 0x68), // f13〜f23
        0x73 => 0x76,
        0x87 => 0x73, // ろ
        0x88 => 0x70, // かな
        0x89 => 0x7d, // ¥
        0x8a => 0x79, // 変換
        0x8b => 0x7b, // 無変換
        _ => return None,
    })
}

/// ctrl shift alt win、続けて右側の同じもの。
const MODIFIERS: [u16; 8] = [
    0x1d,
    0x2a,
    0x38,
    EXTENDED | 0x5b,
    EXTENDED | 0x1d,
    0x36,
    EXTENDED | 0x38,
    EXTENDED | 0x5c,
];

/// HID の番号から仮想キーコード。
fn media_key(usage: u16) -> Option<u16> {
    Some(match usage {
        0xcd => 0xb3,
        0xb5 => 0xb0,
        0xb6 => 0xb1,
        0xb7 => 0xb2,
        0xe2 => 0xad,
        0xe9 => 0xaf,
        0xea => 0xae,
        _ => return None,
    })
}

/// 送る入力 1 つ分。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Input {
    Scan(u16),
    Virtual(u16),
    Click(Click),
}

fn inputs(action: Action) -> Result<Vec<Input>, String> {
    let unsupported = || format!("常駐ツールでは使えない動作です: {action}");
    Ok(match action {
        Action::Disabled => Vec::new(),
        Action::Click(click) => vec![Input::Click(click)],
        Action::Media(usage) => vec![Input::Virtual(media_key(usage).ok_or_else(unsupported)?)],
        Action::Key { mods, key } => {
            let mut inputs: Vec<Input> = (0..8)
                .filter(|i| mods & (1 << i) != 0)
                .map(|i| Input::Scan(MODIFIERS[i]))
                .collect();
            if key != 0 {
                inputs.push(Input::Scan(scan_code(key).ok_or_else(unsupported)?));
            }
            inputs
        }
        Action::Dpi(_) | Action::Raw(_) => return Err(unsupported()),
    })
}

/// 送れる動作かどうか。
pub fn check(action: Action) -> Result<(), String> {
    inputs(action).map(|_| ())
}

pub fn send(outputs: &[Output]) -> Result<(), String> {
    let mut events = Vec::new();
    for output in outputs {
        match *output {
            Output::Press(action) => {
                events.extend(inputs(action)?.into_iter().map(|i| (i, true)));
            }
            Output::Release(action) => {
                events.extend(inputs(action)?.into_iter().rev().map(|i| (i, false)));
            }
        }
    }
    if events.is_empty() {
        return Ok(());
    }
    system::send(&events)
}

#[cfg(windows)]
mod system {
    use super::{EXTENDED, Input};
    use gearstow_core::Click;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
        MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
        MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, SendInput,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{XBUTTON1, XBUTTON2};

    pub fn send(events: &[(Input, bool)]) -> Result<(), String> {
        let inputs: Vec<INPUT> = events.iter().map(|(i, down)| build(*i, *down)).collect();
        // SAFETY: 配列の先頭と要素数、要素の大きさを正しく渡している
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                size_of::<INPUT>() as i32,
            )
        };
        if sent as usize == inputs.len() {
            Ok(())
        } else {
            Err(format!(
                "入力を送れませんでした: {}",
                std::io::Error::last_os_error()
            ))
        }
    }

    fn build(input: Input, down: bool) -> INPUT {
        let up = if down { 0 } else { KEYEVENTF_KEYUP };
        match input {
            Input::Scan(code) => {
                let extended = if code & EXTENDED == EXTENDED {
                    KEYEVENTF_EXTENDEDKEY
                } else {
                    0
                };
                key(0, code & 0xff, KEYEVENTF_SCANCODE | extended | up)
            }
            Input::Virtual(code) => key(code, 0, KEYEVENTF_EXTENDEDKEY | up),
            Input::Click(click) => {
                let (press, release, data) = match click {
                    Click::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
                    Click::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
                    Click::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
                    Click::Back => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON1),
                    Click::Forward => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON2),
                };
                INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: 0,
                            dy: 0,
                            mouseData: data.into(),
                            dwFlags: if down { press } else { release },
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                }
            }
        }
    }

    fn key(virtual_key: u16, scan: u16, flags: u32) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: virtual_key,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }
}

#[cfg(not(windows))]
mod system {
    use super::Input;

    pub fn send(_: &[(Input, bool)]) -> Result<(), String> {
        Err("常駐ツールは、まだ Windows にしか対応していません".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(text: &str) -> Vec<Input> {
        inputs(text.parse().unwrap()).unwrap()
    }

    #[test]
    fn converts_keys() {
        for (text, code) in [
            ("a", 0x1e),
            ("z", 0x2c),
            ("1", 0x02),
            ("0", 0x0b),
            ("enter", 0x1c),
            ("slash", 0x35),
            ("f1", 0x3b),
            ("f12", 0x58),
            ("f13", 0x64),
            ("f24", 0x76),
            ("arrowleft", 0xe04b),
        ] {
            assert_eq!(scan(text), [Input::Scan(code)], "{text}");
        }
        assert_eq!(
            scan("ctrl+win+arrowright"),
            [0x1d, 0xe05b, 0xe04d].map(Input::Scan)
        );
    }

    #[test]
    fn every_named_media_key_is_supported() {
        for (id, _, action) in gearstow_core::keys::NAMED_ACTIONS {
            let supported = !matches!(action, Action::Dpi(_));
            assert_eq!(check(*action).is_ok(), supported, "{id}");
        }
        assert!(check("raw:010203".parse().unwrap()).is_err());
        assert!(check("pause".parse().unwrap()).is_err());
    }

    /// 実際に F24 を送る。`cargo test -p gearstow-agent -- --ignored`
    #[cfg(windows)]
    #[test]
    #[ignore = "この PC にキー入力を送る"]
    fn sends_a_real_key() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_F24};
        let key: Action = "f24".parse().unwrap();
        // SAFETY: 引数はキーの番号だけ
        let is_down = || unsafe { GetAsyncKeyState(VK_F24.into()) } < 0;
        let wait = || std::thread::sleep(std::time::Duration::from_millis(50));
        send(&[Output::Press(key)]).unwrap();
        wait();
        let pressed = is_down();
        send(&[Output::Release(key)]).unwrap();
        wait();
        assert!(pressed);
        assert!(!is_down());
    }
}
