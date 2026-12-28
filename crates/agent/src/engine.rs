//! ボタンの操作を、送り出す動作に変える。
//!
//! ジェスチャーの無いボタンは、押している間ずっと動作も押したままにする。
//! ジェスチャーのあるボタンは、動かさずに離したときに `press` を 1 回送る。

use crate::config::{Config, Direction};
use gearstow_core::Action;
use gearstow_core::logitech::buttons::Button;

/// ジェスチャーと見なす移動量。1000 DPI でおよそ 3 mm。
const THRESHOLD: i32 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Press(Action),
    Release(Action),
}

struct Held {
    button: Button,
    state: State,
}

enum State {
    /// 動作を押したままにしている。
    Pressing(Action),
    /// 動かすか離すかを待っている。
    Waiting { x: i32, y: i32 },
    /// ジェスチャーが決まった。離すまで何もしない。
    Finished,
}

pub struct Engine {
    config: Config,
    /// 押した順。
    held: Vec<Held>,
}

impl Engine {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            held: Vec::new(),
        }
    }

    pub fn is_idle(&self) -> bool {
        self.held.is_empty()
    }

    /// `now` は、いま押されているボタンすべて。
    pub fn held(&mut self, now: &[Button]) -> Vec<Output> {
        let mut out = Vec::new();
        let config = &self.config;
        self.held.retain(|held| {
            if now.contains(&held.button) {
                return true;
            }
            match held.state {
                State::Pressing(action) => out.push(Output::Release(action)),
                State::Waiting { .. } => {
                    if let Some(m) = config.mapping(held.button) {
                        out.extend(tap(m.press));
                    }
                }
                State::Finished => {}
            }
            false
        });
        for button in now {
            if self.held.iter().any(|h| h.button == *button) {
                continue;
            }
            let Some(mapping) = self.config.mapping(*button) else {
                continue;
            };
            let state = if mapping.has_gestures() {
                State::Waiting { x: 0, y: 0 }
            } else {
                out.push(Output::Press(mapping.press));
                State::Pressing(mapping.press)
            };
            self.held.push(Held {
                button: *button,
                state,
            });
        }
        out
    }

    pub fn moved(&mut self, dx: i16, dy: i16) -> Vec<Output> {
        // 動きの通知にはボタンの区別が無いので、最後に押したものの動きと見なす
        let waiting = self.held.iter_mut().rev().find_map(|h| match h.state {
            State::Waiting { x, y } => Some((h, x, y)),
            _ => None,
        });
        let Some((held, x, y)) = waiting else {
            return Vec::new();
        };
        let (x, y) = (x + i32::from(dx), y + i32::from(dy));
        if x.abs().max(y.abs()) < THRESHOLD {
            held.state = State::Waiting { x, y };
            return Vec::new();
        }
        held.state = State::Finished;
        let direction = match (x.abs() > y.abs(), x > 0, y > 0) {
            (true, true, _) => Direction::Right,
            (true, false, _) => Direction::Left,
            (false, _, true) => Direction::Down,
            (false, _, false) => Direction::Up,
        };
        self.config
            .mapping(held.button)
            .and_then(|m| m.gesture(direction))
            .map_or_else(Vec::new, |action| tap(action).into())
    }

    /// 接続が切れたときなど。押したままの動作を離し、待っていた操作は捨てる。
    pub fn reset(&mut self) -> Vec<Output> {
        self.held
            .drain(..)
            .filter_map(|h| match h.state {
                State::Pressing(action) => Some(Output::Release(action)),
                _ => None,
            })
            .collect()
    }
}

fn tap(action: Action) -> [Output; 2] {
    [Output::Press(action), Output::Release(action)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use Button::{Back, Forward, Middle};

    fn engine() -> Engine {
        let text = r#"{"buttons": {
            "back": {"up": "volume-up", "right": "ctrl+c"},
            "forward": {"press": "shift"}
        }}"#;
        Engine::new(Config::parse(text).unwrap())
    }

    fn action(text: &str) -> Action {
        text.parse().unwrap()
    }

    #[test]
    fn plain_buttons_are_held_down() {
        let mut e = engine();
        assert_eq!(e.held(&[Forward]), [Output::Press(action("shift"))]);
        // 別のボタンが加わっても、押し直さない
        assert_eq!(e.held(&[Forward, Middle]), []);
        assert_eq!(e.held(&[Middle]), [Output::Release(action("shift"))]);
        assert!(e.is_idle());
    }

    #[test]
    fn gesture_button_clicks_on_release_when_still() {
        let mut e = engine();
        assert_eq!(e.held(&[Back]), []);
        assert_eq!(e.moved(20, -30), []);
        assert_eq!(e.held(&[]), tap(action("back")));
    }

    #[test]
    fn gesture_fires_once() {
        let mut e = engine();
        e.held(&[Back]);
        assert_eq!(e.moved(10, -100), []);
        assert_eq!(e.moved(10, -100), tap(action("volume-up")));
        assert_eq!(e.moved(0, -500), []);
        assert_eq!(e.held(&[]), []);

        e.held(&[Back]);
        assert_eq!(e.moved(200, 50), tap(action("ctrl+c")));
    }

    #[test]
    fn unassigned_direction_does_nothing() {
        let mut e = engine();
        e.held(&[Back]);
        assert_eq!(e.moved(-300, 0), []);
        assert_eq!(e.held(&[]), []);
    }

    #[test]
    fn motion_belongs_to_the_gesture_button() {
        let mut e = engine();
        e.held(&[Back]);
        e.held(&[Back, Forward]);
        assert_eq!(e.moved(0, -200), tap(action("volume-up")));
        assert_eq!(e.held(&[]), [Output::Release(action("shift"))]);
    }

    #[test]
    fn reset_releases_everything() {
        let mut e = engine();
        e.held(&[Back, Forward]);
        assert_eq!(e.reset(), [Output::Release(action("shift"))]);
        assert!(e.is_idle());
        assert_eq!(e.held(&[]), []);
    }
}
