//! 設定ファイル。
//!
//! 書いていないボタンには触れず、普段の動作のままにする。

use crate::output;
use gearstow_core::logitech::buttons::Button;
use gearstow_core::logitech::protocol::Delivery;
use gearstow_core::{Action, Click};
use serde::Deserialize;
use std::path::{Path, PathBuf};

const SAMPLE: &str = r#"{
  "buttons": {
    "back": {
      "press": "back",
      "up": "volume-up",
      "down": "volume-down",
      "left": "prev-track",
      "right": "next-track"
    },
    "forward": {
      "press": "forward"
    }
  }
}
"#;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    buttons: Buttons,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Buttons {
    middle: Option<Entry>,
    back: Option<Entry>,
    forward: Option<Entry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    press: Option<String>,
    up: Option<String>,
    down: Option<String>,
    left: Option<String>,
    right: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapping {
    pub button: Button,
    pub press: Action,
    /// 上、下、左、右の順。
    gestures: [Option<Action>; 4],
}

impl Mapping {
    pub fn has_gestures(&self) -> bool {
        self.gestures.iter().any(Option::is_some)
    }

    pub fn gesture(&self, direction: Direction) -> Option<Action> {
        self.gestures[direction as usize]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config(Vec<Mapping>);

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("{} を読めません: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// 見本を新しく作る。すでにあるファイルは書き換えない。
    pub fn create_sample(path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut file = std::fs::File::create_new(path)?;
        std::io::Write::write_all(&mut file, SAMPLE.as_bytes())
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        // メモ帳などが先頭に付ける印
        let text = text.trim_start_matches('\u{feff}');
        let File { buttons } =
            serde_json::from_str(text).map_err(|e| format!("書き方が正しくありません: {e}"))?;
        let entries = [
            ("middle", Button::Middle, Click::Middle, buttons.middle),
            ("back", Button::Back, Click::Back, buttons.back),
            ("forward", Button::Forward, Click::Forward, buttons.forward),
        ];
        let mut mappings = Vec::new();
        for (name, button, standard, entry) in entries {
            let Some(entry) = entry else { continue };
            let action = |key: &str, text: Option<String>| -> Result<Option<Action>, String> {
                let Some(text) = text else { return Ok(None) };
                let action: Action = text.parse().map_err(|e| format!("{name}.{key}: {e}"))?;
                output::check(action).map_err(|e| format!("{name}.{key}: {e}"))?;
                Ok(Some(action))
            };
            mappings.push(Mapping {
                button,
                press: action("press", entry.press)?.unwrap_or(Action::Click(standard)),
                gestures: [
                    action("up", entry.up)?,
                    action("down", entry.down)?,
                    action("left", entry.left)?,
                    action("right", entry.right)?,
                ],
            });
        }
        if mappings.is_empty() {
            return Err("割り当てが 1 つもありません".into());
        }
        Ok(Self(mappings))
    }

    pub fn mapping(&self, button: Button) -> Option<&Mapping> {
        self.0.iter().find(|m| m.button == button)
    }

    pub fn deliveries(&self) -> Vec<(Button, Delivery)> {
        self.0
            .iter()
            .map(|m| {
                let delivery = if m.has_gestures() {
                    Delivery::NotifyWithMotion
                } else {
                    Delivery::Notify
                };
                (m.button, delivery)
            })
            .collect()
    }

    /// 画面に出す一覧。
    pub fn describe(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for m in &self.0 {
            let name = match m.button {
                Button::Middle => "中",
                Button::Back => "戻る",
                Button::Forward => "進む",
            };
            lines.push(format!("{name}: {}", m.press));
            let arrows = ["上", "下", "左", "右"];
            for (arrow, action) in arrows.iter().zip(m.gestures) {
                if let Some(action) = action {
                    lines.push(format!("{name} を押しながら{arrow}へ: {action}"));
                }
            }
        }
        lines
    }
}

/// 既定の設定ファイルの場所。
pub fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("GearStow").join("agent.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_is_valid() {
        let config = Config::parse(SAMPLE).unwrap();
        assert_eq!(
            config.deliveries(),
            [
                (Button::Back, Delivery::NotifyWithMotion),
                (Button::Forward, Delivery::Notify),
            ]
        );
        assert!(config.mapping(Button::Middle).is_none());
        assert!(Config::parse(&format!("\u{feff}{SAMPLE}")).is_ok());
    }

    #[test]
    fn press_defaults_to_the_usual_click() {
        let config = Config::parse(r#"{"buttons": {"middle": {"up": "ctrl+c"}}}"#).unwrap();
        let middle = config.mapping(Button::Middle).unwrap();
        assert_eq!(middle.press, Action::Click(Click::Middle));
        assert_eq!(
            middle.gesture(Direction::Up),
            Some("ctrl+c".parse().unwrap())
        );
        assert_eq!(middle.gesture(Direction::Left), None);
    }

    #[test]
    fn explains_mistakes() {
        for (text, expected) in [
            ("{", "書き方"),
            (r#"{"buttons": {}}"#, "1 つも"),
            (r#"{"buttons": {"left": {"press": "a"}}}"#, "left"),
            (r#"{"buttons": {"back": {"pres": "a"}}}"#, "pres"),
            (r#"{"buttons": {"back": {"press": "あ"}}}"#, "back.press"),
            (r#"{"buttons": {"back": {"up": "dpi-up"}}}"#, "back.up"),
        ] {
            let error = Config::parse(text).unwrap_err();
            assert!(error.contains(expected), "{text}: {error}");
        }
    }
}
