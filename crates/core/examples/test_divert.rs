//! Bolt レシーバーのマウスの中・戻る・進むを、しばらく PC 側で受け取ってみる。
//! 変更は電源を切るまでの一時的なもので、終わるときに元へ戻して確かめる。
//! 引数: 登録番号 [ボタンだけの秒数 動きも受け取る秒数]。秒数を 0 にすると元に戻すだけ。

use gearstow_core::hid::{self, HidChannel};
use gearstow_core::logitech::protocol::{Delivery, Link, q};
use std::time::{Duration, Instant};

const CONTROLS: [(u16, &str); 3] = [(0x52, "中"), (0x53, "戻る"), (0x56, "進む")];
const REPROG_CONTROLS: u16 = 0x1b04;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<u64> = std::env::args()
        .skip(1)
        .map(|a| a.parse())
        .collect::<Result<_, _>>()?;
    let slot = u8::try_from(*args.first().ok_or("登録番号を指定してください")?)?;
    let seconds = |i| Duration::from_secs(args.get(i).copied().unwrap_or(0).min(60));

    let all = hid::enumerate()?;
    let find = |usage| {
        all.iter()
            .find(|i| (i.vid, i.pid, i.usage_page, i.usage) == (0x046d, 0xc548, 0xff00, usage))
            .ok_or("Bolt レシーバーが見つかりません")
    };
    let mut link = Link::new(
        Box::new(HidChannel::open(find(2)?)?),
        Box::new(HidChannel::open(find(1)?)?),
        slot,
    );
    let result = receive(&mut link, seconds(1), seconds(2));
    // 途中で失敗しても、必ず元に戻す
    let restored = restore(&mut link);
    result?;
    restored
}

fn receive(
    link: &mut Link,
    buttons: Duration,
    motion: Duration,
) -> Result<(), Box<dyn std::error::Error>> {
    let feature = link.feature_number(REPROG_CONTROLS)?;
    for (delivery, period) in [
        (Delivery::Notify, buttons),
        (Delivery::NotifyWithMotion, motion),
    ] {
        if period.is_zero() {
            continue;
        }
        for (cid, _) in CONTROLS {
            link.set_delivery(cid, delivery)?;
        }
        println!("== {delivery:?} {} 秒", period.as_secs());
        let start = Instant::now();
        let (mut count, mut x, mut y) = (0, 0i32, 0i32);
        while let Some(left) = period.checked_sub(start.elapsed()) {
            let Some(n) = link.next_notification(left)? else {
                continue;
            };
            let at = start.elapsed().as_secs_f32();
            let word = |i: usize| u16::from_be_bytes([n.params[i], n.params[i + 1]]);
            if n.feature == feature && n.event == 1 {
                count += 1;
                x += i32::from(word(0) as i16);
                y += i32::from(word(2) as i16);
                continue;
            }
            if count > 0 {
                println!("  {at:6.2} 動き {count} 回、合計 横 {x} 縦 {y}");
                (count, x, y) = (0, 0, 0);
            }
            if n.feature == feature && n.event == 0 {
                let held: Vec<String> = [0, 2, 4, 6]
                    .map(word)
                    .into_iter()
                    .filter(|cid| *cid != 0)
                    .map(|cid| {
                        let known = CONTROLS.iter().find(|(c, _)| *c == cid);
                        known.map_or(format!("{cid:04x}"), |(_, name)| (*name).to_owned())
                    })
                    .collect();
                println!("  {at:6.2} 押しているボタン: [{}]", held.join(" "));
            } else {
                println!("  {at:6.2} その他の通知: {n:02x?}");
            }
        }
        if count > 0 {
            println!("  最後 動き {count} 回、合計 横 {x} 縦 {y}");
        }
    }
    Ok(())
}

fn restore(link: &mut Link) -> Result<(), Box<dyn std::error::Error>> {
    let mut failed = Vec::new();
    for (cid, name) in CONTROLS {
        let restored = (0..5).any(|_| {
            // 応答が届かなくても、変わったかどうかは読み戻して決める
            let _ = link.set_delivery(cid, Delivery::Standard);
            link.query(q::CONTROL_REPORTING, &cid.to_be_bytes())
                .is_ok_and(|r| r[..2] == cid.to_be_bytes() && r[2..6] == [0; 4])
        });
        if !restored {
            failed.push(name);
        }
    }
    if failed.is_empty() {
        println!("== 元の届け方に戻し、読み戻して確かめました");
        Ok(())
    } else {
        Err(format!(
            "元に戻せていません: {}。マウスの電源を入れ直してください",
            failed.join("、")
        )
        .into())
    }
}
