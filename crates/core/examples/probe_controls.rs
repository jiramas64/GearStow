//! Logitech のマウスのボタンとホイールについて、PC 側で受け取れるものを調べる読み取り専用ツール。
//! 引数はレシーバーでの登録番号 (省略すると 1〜6 とケーブル直結をすべて調べる)。

use gearstow_core::hid::{self, HidChannel};
use gearstow_core::logitech::protocol::{DIRECT, Link, Query, q};

fn hex(bytes: &[u8]) -> String {
    let parts: Vec<_> = bytes.iter().map(|b| format!("{b:02x}")).collect();
    parts.join(" ")
}

fn show(link: &mut Link, name: &str, query: Query) {
    match link.query(query, &[]) {
        Ok(r) => println!("    {name:14} {}", hex(&r)),
        Err(e) => println!("    {name:14} {e}"),
    }
}

/// 公開資料にある性質の名前。知らないビットは 16 進で残す。
fn flags(bits: u16) -> String {
    const NAMES: [(u16, &str); 12] = [
        (0x0001, "mouse"),
        (0x0002, "fkey"),
        (0x0004, "hotkey"),
        (0x0008, "fn-toggle"),
        (0x0010, "remappable"),
        (0x0020, "divertable"),
        (0x0040, "persist-divertable"),
        (0x0080, "virtual"),
        (0x0100, "raw-xy"),
        (0x0200, "force-raw-xy"),
        (0x0400, "analytics"),
        (0x0800, "raw-wheel"),
    ];
    let mut parts: Vec<String> = NAMES
        .iter()
        .filter(|(bit, _)| bits & bit != 0)
        .map(|(_, name)| (*name).to_owned())
        .collect();
    if bits & 0xf000 != 0 {
        parts.push(format!("{:04x}", bits & 0xf000));
    }
    parts.join(",")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let only: Option<u8> = std::env::args().nth(1).and_then(|n| n.parse().ok());
    let all = hid::enumerate()?;
    for long in all
        .iter()
        .filter(|i| (i.vid, i.usage_page, i.usage) == (0x046d, 0xff00, 2))
    {
        let Some(short) = all
            .iter()
            .find(|i| (i.vid, i.pid, i.usage_page, i.usage) == (0x046d, long.pid, 0xff00, 1))
        else {
            continue;
        };
        println!("{:04x}:{:04x} {}", long.vid, long.pid, long.product);
        for index in [1, 2, 3, 4, 5, 6, DIRECT] {
            if only.is_some_and(|n| n != index) {
                continue;
            }
            let mut link = Link::new(
                Box::new(HidChannel::open(long)?),
                Box::new(HidChannel::open(short)?),
                index,
            );
            match link.query(q::ROOT_PING, &[0, 0, 0x5a]) {
                Ok(r) => println!("  [{index:02x}] HID++ {}.{}", r[0], r[1]),
                Err(e) => {
                    println!("  [{index:02x}] {e}");
                    continue;
                }
            }
            for i in 1..=link.query(q::FEATURE_COUNT, &[])?[0] {
                let r = link.query(q::FEATURE_ID, &[i])?;
                println!(
                    "    {i:2}: {:02x}{:02x} v{} type {:02x}",
                    r[0], r[1], r[3], r[2]
                );
            }
            let count = link.query(q::CONTROL_COUNT, &[]).map_or(0, |r| r[0]);
            println!("    ボタン {count} 個");
            for i in 0..count {
                let r = link.query(q::CONTROL_INFO, &[i])?;
                let now = link.query(q::CONTROL_REPORTING, &r[..2])?;
                println!(
                    "      cid {:02x}{:02x} task {:02x}{:02x} pos {} group {} mask {:02x} [{}]  今: {}",
                    r[0],
                    r[1],
                    r[2],
                    r[3],
                    r[5],
                    r[6],
                    r[7],
                    flags(u16::from_be_bytes([r[8], r[4]])),
                    hex(&now[..6]),
                );
            }
            show(&mut link, "wheel caps", q::WHEEL_CAPS);
            show(&mut link, "wheel mode", q::WHEEL_MODE);
            show(&mut link, "thumb info", q::THUMB_WHEEL_INFO);
            show(&mut link, "thumb status", q::THUMB_WHEEL_STATUS);
        }
    }
    Ok(())
}
