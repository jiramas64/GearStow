//! ボタンの操作を PC 側で受け取る。常駐ツールが使う。
//!
//! 変更はマウスの電源を切るまでの一時的なもの。受け取っている間、ボタンは
//! 普段の動作をしないので、使い終わったら必ず元に戻す ([`Drop`] でも戻す)。

use super::protocol::{Delivery, Link, Notification, q, read_paired};
use super::{BOLT_RECEIVER, RECEIVER_SLOTS, USAGE_LONG, USAGE_PAGE, USAGE_SHORT, VID};
use crate::hid::{self, HidChannel};
use crate::lock::DeviceLock;
use crate::{Error, Result};
use std::time::{Duration, Instant};

const REPROG_CONTROLS: u16 = 0x1b04;
const WIRELESS_STATUS: u16 = 0x1d4b;
const LOCK_TIMEOUT: Duration = Duration::from_secs(5);
/// サインアウトのとき Windows が待つのは 5 秒ほどなので、それより早く諦める。
const RESTORE_LIMIT: Duration = Duration::from_secs(3);
const RESTORE_LOCK_TIMEOUT: Duration = Duration::from_millis(500);
/// 実機で確かめた機種。レシーバーが覚えている名前に含まれる文字で見分ける。
const VERIFIED_NAME: &str = "M650";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Button {
    Middle,
    Back,
    Forward,
}

impl Button {
    pub const ALL: [Self; 3] = [Self::Middle, Self::Back, Self::Forward];

    fn control(self) -> u16 {
        match self {
            Self::Middle => 0x52,
            Self::Back => 0x53,
            Self::Forward => 0x56,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ButtonEvent {
    /// 受け取っているボタンのうち、いま押されているものすべて。
    Held(Vec<Button>),
    /// ボタンを押している間の動き。右と下が正。
    Motion { x: i16, y: i16 },
    /// 電源を入れ直したなど。受け取りの設定が消えているので、やり直す。
    Reconnected,
}

pub struct ButtonMouse {
    link: Link,
    name: String,
    controls: u8,
    /// 再接続の通知に対応していなければ 0。
    status: u8,
    changed: bool,
}

impl ButtonMouse {
    /// Bolt レシーバーに登録された対応マウスを探す。
    ///
    /// マウスが休止中なら [`Error::Asleep`]。
    pub fn find() -> Result<Self> {
        let _lock = DeviceLock::acquire(LOCK_TIMEOUT)?;
        let all = hid::enumerate()?;
        let collection = |usage| {
            all.iter().filter(move |i| {
                (i.vid, i.pid, i.usage_page, i.usage) == (VID, BOLT_RECEIVER, USAGE_PAGE, usage)
            })
        };
        // レシーバーが複数あると、長短の組を見分けられない
        let (Some(long), Some(short), None) = (
            collection(USAGE_LONG).next(),
            collection(USAGE_SHORT).next(),
            collection(USAGE_LONG).nth(1),
        ) else {
            return Err(Error::NotFound);
        };
        let mut long = HidChannel::open(long)?;
        let mut short = HidChannel::open(short)?;
        for slot in 1..=RECEIVER_SLOTS {
            if let Some(paired) = read_paired(&mut long, &mut short, slot)?
                && paired.kind == 2
                && paired.name.contains(VERIFIED_NAME)
            {
                let link = Link::new(Box::new(long), Box::new(short), slot);
                return Self::connect(link, super::display_name(&paired.name));
            }
        }
        Err(Error::NotFound)
    }

    fn connect(mut link: Link, name: String) -> Result<Self> {
        let controls = link.feature_number(REPROG_CONTROLS)?;
        if controls == 0 {
            return Err(Error::Unsupported("ボタンの受け取り"));
        }
        let status = link.feature_number(WIRELESS_STATUS)?;
        Ok(Self {
            link,
            name,
            controls,
            status,
            changed: false,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// 届け方を設定し、読み戻して確かめる。`wanted` に無いボタンは標準に戻す。
    ///
    /// 通信の間に届いた通知は失われるので、押している途中には呼ばない。
    pub fn apply(&mut self, wanted: &[(Button, Delivery)]) -> Result<()> {
        let _lock = DeviceLock::acquire(LOCK_TIMEOUT)?;
        // 応答が届かなくても変わっていることがあるので、先に印を付ける
        self.changed = true;
        for button in Button::ALL {
            let delivery = delivery_of(wanted, button);
            self.link.set_delivery(button.control(), delivery)?;
            if self.delivery(button)? != Some(delivery) {
                return Err(Error::NotApplied);
            }
        }
        Ok(())
    }

    /// 設定が残っているか。[`Self::apply`] と同じく、押している途中には呼ばない。
    pub fn is_applied(&mut self, wanted: &[(Button, Delivery)]) -> Result<bool> {
        let _lock = DeviceLock::acquire(LOCK_TIMEOUT)?;
        for button in Button::ALL {
            if self.delivery(button)? != Some(delivery_of(wanted, button)) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn delivery(&mut self, button: Button) -> Result<Option<Delivery>> {
        let cid = button.control().to_be_bytes();
        let r = self.link.query(q::CONTROL_REPORTING, &cid)?;
        if r[..2] != cid {
            return Ok(None);
        }
        Ok(Delivery::from_report(r[2]))
    }

    /// すべて標準の届け方に戻し、読み戻して確かめる。
    pub fn restore(&mut self) -> Result<()> {
        // ボタンが効かないまま残るほうが困るので、ほかのソフトが使用中でも続ける
        let _lock = DeviceLock::acquire(RESTORE_LOCK_TIMEOUT);
        let deadline = Instant::now() + RESTORE_LIMIT;
        for button in Button::ALL {
            loop {
                // 応答が届かなくても変わっていることがあるので、読み戻しで決める
                let sent = self.link.set_delivery(button.control(), Delivery::Standard);
                match (self.delivery(button), sent) {
                    (Ok(Some(Delivery::Standard)), _) => break,
                    // レシーバーが抜かれている
                    (Err(e @ Error::Hid(_)), _) => return Err(e),
                    (Err(e), _) | (Ok(_), Err(e)) if Instant::now() >= deadline => {
                        return Err(e);
                    }
                    (Ok(_), Ok(())) if Instant::now() >= deadline => {
                        return Err(Error::NotApplied);
                    }
                    _ => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        }
        self.changed = false;
        Ok(())
    }

    /// 次の操作を待つ。時間切れなら `None`。
    pub fn next_event(&mut self, timeout: Duration) -> Result<Option<ButtonEvent>> {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.link.next_notification(left)? {
                None => return Ok(None),
                Some(n) => {
                    if let Some(event) = self.interpret(&n) {
                        return Ok(Some(event));
                    }
                }
            }
        }
    }

    fn interpret(&self, n: &Notification) -> Option<ButtonEvent> {
        let word = |i: usize| u16::from_be_bytes([n.params[i], n.params[i + 1]]);
        if n.feature == self.controls {
            return match n.event {
                0 => Some(ButtonEvent::Held(
                    [0, 2, 4, 6]
                        .into_iter()
                        .filter_map(|i| Button::ALL.into_iter().find(|b| b.control() == word(i)))
                        .collect(),
                )),
                1 => Some(ButtonEvent::Motion {
                    x: word(0) as i16,
                    y: word(2) as i16,
                }),
                _ => None,
            };
        }
        (self.status != 0 && n.feature == self.status && n.event == 0)
            .then_some(ButtonEvent::Reconnected)
    }
}

impl Drop for ButtonMouse {
    fn drop(&mut self) {
        if self.changed {
            let _ = self.restore();
        }
    }
}

fn delivery_of(wanted: &[(Button, Delivery)], button: Button) -> Delivery {
    wanted
        .iter()
        .find(|(b, _)| *b == button)
        .map_or(Delivery::Standard, |(_, d)| *d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::Channel;
    use std::collections::{HashMap, VecDeque};
    use std::sync::{Arc, Mutex};

    const SLOT: u8 = 2;

    /// 0x1b04 を 8 番、0x1d4b を 4 番に持つマウス。
    #[derive(Default)]
    struct Fake {
        flags: HashMap<u8, u8>,
        replies: VecDeque<[u8; 20]>,
        /// この回数だけ、設定の命令を無視する。
        ignore: usize,
    }

    struct End(Arc<Mutex<Fake>>, bool);

    impl Channel for End {
        fn write(&mut self, r: &[u8]) -> Result<()> {
            let mut fake = self.0.lock().unwrap();
            let mut reply = [0; 20];
            reply[..4].copy_from_slice(&r[..4]);
            match (r[2], r[3] >> 4) {
                (0, 0) => {
                    reply[4] = match u16::from_be_bytes([r[4], r[5]]) {
                        REPROG_CONTROLS => 8,
                        WIRELESS_STATUS => 4,
                        _ => 0,
                    }
                }
                (8, 2) => {
                    reply[4..6].copy_from_slice(&r[4..6]);
                    reply[6] = fake.flags.get(&r[5]).copied().unwrap_or(0);
                }
                (8, 3) => {
                    assert_eq!(r[6] & 0x0c, 0, "電源を切っても残る設定を変えようとした");
                    if fake.ignore > 0 {
                        fake.ignore -= 1;
                    } else {
                        fake.flags.insert(r[5], r[6] & 0x11);
                    }
                    reply[4..9].copy_from_slice(&r[4..9]);
                }
                other => panic!("想定外の命令 {other:?}"),
            }
            fake.replies.push_back(reply);
            Ok(())
        }

        fn read(&mut self, buf: &mut [u8], _: Duration) -> Result<Option<usize>> {
            if !self.1 {
                return Ok(None);
            }
            Ok(self.0.lock().unwrap().replies.pop_front().map(|r| {
                buf[..20].copy_from_slice(&r);
                20
            }))
        }
    }

    fn mouse() -> (ButtonMouse, Arc<Mutex<Fake>>) {
        let fake = Arc::new(Mutex::new(Fake::default()));
        let end = |long| Box::new(End(fake.clone(), long));
        let link = Link::new(end(true), end(false), SLOT);
        (
            ButtonMouse::connect(link, "test".into()).unwrap(),
            fake.clone(),
        )
    }

    fn notify(fake: &Mutex<Fake>, feature: u8, event: u8, params: &[u8]) {
        let mut report = [0; 20];
        report[..4].copy_from_slice(&[0x11, SLOT, feature, event << 4]);
        report[4..4 + params.len()].copy_from_slice(params);
        fake.lock().unwrap().replies.push_back(report);
    }

    #[test]
    fn applies_and_restores() {
        let (mut mouse, fake) = mouse();
        let wanted = [
            (Button::Middle, Delivery::Notify),
            (Button::Back, Delivery::NotifyWithMotion),
        ];
        assert!(!mouse.is_applied(&wanted).unwrap());
        mouse.apply(&wanted).unwrap();
        assert!(mouse.is_applied(&wanted).unwrap());
        let expected = HashMap::from([(0x52, 0x01), (0x53, 0x11), (0x56, 0)]);
        assert_eq!(fake.lock().unwrap().flags, expected);

        // 一度では戻らなくても、読み戻しながらやり直す
        fake.lock().unwrap().ignore = 2;
        drop(mouse);
        assert!(fake.lock().unwrap().flags.values().all(|f| *f == 0));
    }

    #[test]
    fn reports_a_setting_that_did_not_stick() {
        let (mut mouse, fake) = mouse();
        fake.lock().unwrap().ignore = 1;
        let result = mouse.apply(&[(Button::Middle, Delivery::Notify)]);
        assert!(matches!(result, Err(Error::NotApplied)));
    }

    #[test]
    fn interprets_notifications() {
        let (mut mouse, fake) = mouse();
        notify(&fake, 8, 0, &[0, 0x53, 0, 0x52]);
        notify(&fake, 7, 0, &[1]); // 電池など、関係のない通知
        notify(&fake, 8, 1, &[0xff, 0xfe, 0, 3]);
        notify(&fake, 8, 0, &[]);
        notify(&fake, 4, 0, &[1, 1, 1]);
        let mut next = || mouse.next_event(Duration::ZERO).unwrap();
        let held = vec![Button::Back, Button::Middle];
        assert_eq!(next(), Some(ButtonEvent::Held(held)));
        // 関係のない通知は、時間が残っていれば読み飛ばす
        let mut event = next();
        if event.is_none() {
            event = next();
        }
        assert_eq!(event, Some(ButtonEvent::Motion { x: -2, y: 3 }));
        assert_eq!(next(), Some(ButtonEvent::Held(vec![])));
        assert_eq!(next(), Some(ButtonEvent::Reconnected));
        assert_eq!(next(), None);
    }
}
