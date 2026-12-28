//! 割り当ての番号 (VIA プロトコル 12) と、その名前。

use super::layer_name;
use crate::keys;
use crate::model::Action;
use std::ops::RangeInclusive;

/// 短押しと長押しで動作を分けるボタン。中身は別の場所に入っている。
pub(super) const TAP_HOLD: u16 = 0x7e29;
pub(super) const LEFT_CLICK: u16 = 0x00d1;
/// 「ダイヤルを押す」に最初から入っている番号。意味は分かっていない。
const DIAL_PRESS: u16 = 0x522b;
const PLAIN_KEYS: RangeInclusive<u16> = 0x04..=0xa4;

/// (番号, CLI での名前, 説明)
const NAMED: &[(u16, &str, &str)] = &[
    (0x0000, "disabled", "無効"),
    (0x0001, "transparent", "下のレイヤーと同じ"),
    (LEFT_CLICK, "left", "左クリック"),
    (0x00d2, "right", "右クリック"),
    (0x00d3, "middle", "中クリック"),
    (0x00d4, "back", "戻る"),
    (0x00d5, "forward", "進む"),
    (0x7e2e, "double-click", "左ダブルクリック"),
    (0x00d9, "scroll-up", "上にスクロール"),
    (0x00da, "scroll-down", "下にスクロール"),
    (0x00db, "scroll-left", "左にスクロール"),
    (0x00dc, "scroll-right", "右にスクロール"),
    (0x522a, "scroll-hold", "ボールでスクロール (押している間)"),
    (0x5229, "gesture-hold", "ジェスチャー (押している間)"),
    (0x7e2c, "dpi-loop", "DPI 切替"),
    (0x7e25, "dpi-up", "DPI を次の段へ"),
    (0x7e26, "dpi-down", "DPI を前の段へ"),
    (0x7e2f, "dpi-custom", "カスタム DPI"),
    (0x7e2d, "polling-loop", "ポーリングレート切替"),
    (0x7e28, "polling-next", "ポーリングレートを次の値へ"),
    (0x7e27, "polling-prev", "ポーリングレートを前の値へ"),
    (0x7e2b, "orientation-loop", "向きの切替"),
    (0x00ae, "play-pause", "再生/一時停止"),
    (0x00ab, "next-track", "次の曲"),
    (0x00ac, "prev-track", "前の曲"),
    (0x00ad, "stop", "停止"),
    (0x00a8, "mute", "ミュート"),
    (0x00a9, "volume-up", "音量を上げる"),
    (0x00aa, "volume-down", "音量を下げる"),
    (0x00b6, "browser-back", "ブラウザーの戻る"),
    (0x00b7, "browser-forward", "ブラウザーの進む"),
    (0x00b9, "browser-refresh", "ブラウザーの再読み込み"),
    (0x00cd, "pointer-up", "ポインターを上へ"),
    (0x00ce, "pointer-down", "ポインターを下へ"),
    (0x00cf, "pointer-left", "ポインターを左へ"),
    (0x00d0, "pointer-right", "ポインターを右へ"),
];

/// 公式ドライバーでの番号 `n` のレイヤーに対する動作。
const LAYER_ACTIONS: [(u16, &str, &str); 3] = [
    (0x5221, "layer-hold", "(押している間)"),
    (0x5261, "layer-toggle", "のオン/オフ"),
    (0x5201, "layer-switch", "に切替"),
];
const LAYERS: u16 = 8;
const ORIENTATION: u16 = 0x7e1c;

/// 意味の分かっている番号だけ説明を返す。
fn known(code: u16) -> Option<String> {
    if let Some((.., name)) = NAMED.iter().find(|(c, ..)| *c == code) {
        return Some((*name).into());
    }
    let [high, low] = code.to_be_bytes();
    for (first, _, suffix) in LAYER_ACTIONS {
        // 0 番 (ベース) は公式ドライバーでは選べない
        if (first - 1..first + LAYERS).contains(&code) {
            return Some(format!(
                "{} {suffix}",
                layer_name((code + 1 - first).into())
            ));
        }
    }
    Some(match code {
        0x00e0..=0x00e7 => keys::usage_name(low),
        _ if PLAIN_KEYS.contains(&code) => keys::usage_name(low),
        // 上位バイトは修飾キー。bit 4 が立っていれば右側
        0x0100..=0x1fff if PLAIN_KEYS.contains(&low.into()) && high & 0x0f != 0 => Action::Key {
            mods: (high & 0x0f) << if high & 0x10 != 0 { 4 } else { 0 },
            key: low,
        }
        .to_string(),
        0x7700..=0x770f => format!("マクロ {low}"),
        0x7e1c..=0x7e23 => format!("向きを {}° に", (code - ORIENTATION) * 45),
        _ => return None,
    })
}

pub fn describe(code: u16) -> String {
    match code {
        TAP_HOLD => "短押し / 長押し".into(),
        _ => known(code).unwrap_or_else(|| format!("0x{code:04x} (意味は未確認)")),
    }
}

/// `control` に書き込んでよい番号か。意味の分からない番号には、ペアリングや
/// ファームウェアの書き換えを始めるものがあるので断る。
pub fn is_assignable(control: &str, code: u16) -> bool {
    known(code).is_some() || (control == "press" && code == DIAL_PRESS)
}

/// 画面に出す選択肢。キー入力は数が多いので含まない。
pub fn choices(control: &str) -> Vec<u16> {
    let mut codes: Vec<u16> = NAMED.iter().map(|(code, ..)| *code).collect();
    for (first, ..) in LAYER_ACTIONS {
        codes.extend(first..first + LAYERS);
    }
    codes.extend(ORIENTATION..ORIENTATION + 8);
    if control == "press" {
        codes.push(DIAL_PRESS);
    }
    codes
}

/// キー入力の番号なら、`ctrl+c` のような表記を返す。
pub fn key_text(code: u16) -> Option<String> {
    let is_key = matches!(code, 0x04..=0xa4 | 0xe0..=0xe7 | 0x0100..=0x1fff);
    known(code).filter(|_| is_key)
}

/// `ctrl+c` のようなキー入力を番号にする。
pub fn parse_key(text: &str) -> Option<u16> {
    let Ok(Action::Key { mods, key }) = text.parse() else {
        return None;
    };
    if key == 0 {
        // 修飾キーだけなら 1 つまで
        return (mods.count_ones() == 1).then(|| 0xe0 + mods.trailing_zeros() as u16);
    }
    // 左右の修飾キーを混ぜた番号は作れない
    let high = match (mods & 0x0f, mods >> 4) {
        (left, 0) => left,
        (0, right) => 0x10 | right,
        _ => return None,
    };
    PLAIN_KEYS
        .contains(&key.into())
        .then(|| u16::from_be_bytes([high, key]))
}

/// CLI での表記を番号にする。例: `middle` `ctrl+c` `layer-hold:1` `0x522b`
pub fn parse(text: &str) -> Option<u16> {
    let text = text.trim().to_ascii_lowercase();
    if let Some((code, ..)) = NAMED.iter().find(|(_, id, _)| *id == text) {
        return Some(*code);
    }
    if let Some((name, n)) = text.split_once(':') {
        let n: u16 = n.parse().ok()?;
        return match name {
            "macro" if n < 16 => Some(0x7700 + n),
            "orientation" if n < 360 && n.is_multiple_of(45) => Some(ORIENTATION + n / 45),
            _ => LAYER_ACTIONS
                .iter()
                .find(|(_, id, _)| *id == name && n < LAYERS)
                .map(|(first, ..)| first + n),
        };
    }
    match text.strip_prefix("0x") {
        // 4 桁は番号、2 桁はキー
        Some(hex) if hex.len() == 4 => u16::from_str_radix(hex, 16).ok(),
        _ => parse_key(&text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_keycodes() {
        for (code, text) in [
            (0x0006, "c"),
            (0x0119, "ctrl+v"),
            (0x0435, "alt+grave"),
            (0x1106, "rctrl+c"),
            (0x00e3, "win"),
            (0x5222, "レイヤー 1 (押している間)"),
            (0x5220, "ベース (押している間)"),
            (0x5208, "レイヤー 7 に切替"),
            (0x7e1e, "向きを 90° に"),
            (0x522b, "0x522b (意味は未確認)"),
            (0x0100, "0x0100 (意味は未確認)"),
            (0xffff, "0xffff (意味は未確認)"),
        ] {
            assert_eq!(describe(code), text);
        }
    }

    #[test]
    fn parses_names() {
        for (text, code) in [
            ("middle", 0x00d3),
            ("Ctrl+V", 0x0119),
            ("alt+grave", 0x0435),
            ("rctrl+c", 0x1106),
            ("win", 0x00e3),
            ("f13", 0x0068),
            ("0x64", 0x0064),
            ("layer-hold:1", 0x5222),
            ("layer-switch:0", 0x5201),
            ("orientation:90", 0x7e1e),
            ("macro:15", 0x770f),
            ("0x522b", 0x522b),
        ] {
            assert_eq!(parse(text), Some(code), "{text}");
        }
        for text in [
            "",
            "layer-hold:8",
            "orientation:50",
            "macro:16",
            "ctrl+shift",
            "ctrl+rshift+a",
            "foo",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
        for (code, id, _) in NAMED {
            assert_eq!(parse(id), Some(*code));
        }
    }

    #[test]
    fn only_known_codes_are_assignable() {
        for control in ["01", "press", "cw"] {
            for code in choices(control) {
                assert!(is_assignable(control, code), "{code:04x}");
            }
        }
        // 7e00 番台の残りには、ペアリングなどが含まれる
        for code in [
            0x7e00, 0x7e1b, 0x7e24, TAP_HOLD, 0x7e2a, 0x7e30, 0x7c00, 0x522b, 0xffff,
        ] {
            assert!(!is_assignable("01", code), "{code:04x}");
        }
        assert!(is_assignable("press", 0x522b));
        assert_eq!(key_text(0x0119).as_deref(), Some("ctrl+v"));
        assert_eq!(key_text(0x00d1), None);
        assert_eq!(key_text(0x00a9), None);
    }
}
