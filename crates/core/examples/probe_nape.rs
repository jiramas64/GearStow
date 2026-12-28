//! Keychron Nape Pro を調べる読み取り専用ツール。
//! 1.1.6 と 1.3.0 の両方で読み取りと分かっている命令だけを、その間の版に送る。
//! 1.3.0 だけの命令は 1.3.0 以降にしか送らない。1.3.3 は資料が無く、1.3.0 の命令で調べる。
//! 引数に数を渡すと、最初のその数だけを送る。
//! 受信機 (d026) には送らない。ほかの製品では書き込みになる番号を使うため。

use rustpulsar_core::hid::{self, Channel, HidChannel};
use std::time::Duration;

fn ask(channel: &mut HidChannel, request: &[u8]) -> rustpulsar_core::Result<Option<Vec<u8>>> {
    let mut report = [0u8; 33];
    report[1..=request.len()].copy_from_slice(request);
    let mut buf = [0u8; 64];
    while channel.read(&mut buf, Duration::ZERO)?.is_some() {}
    channel.write(&report)?;
    for _ in 0..20 {
        let Some(n) = channel.read(&mut buf, Duration::from_millis(100))? else {
            continue;
        };
        let echo = if request[0] == 0xa7 { 2 } else { 1 };
        if buf[..n].starts_with(&request[..echo]) {
            return Ok(Some(buf[..n].to_vec()));
        }
    }
    Ok(None)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let all = hid::enumerate()?;
    for i in all
        .iter()
        .filter(|i| (i.vid, i.pid, i.usage_page, i.usage) == (0x3434, 0x0440, 0xff60, 0x61))
    {
        println!("{:04x}:{:04x} {}", i.vid, i.pid, i.product);
        let mut channel = HidChannel::open(i)?;
        let version = ask(&mut channel, &[0xa1])?.ok_or("応答がありません")?;
        let text: Vec<u8> = version[1..]
            .iter()
            .copied()
            .take_while(|b| *b != 0)
            .collect();
        let text = String::from_utf8_lossy(&text).into_owned();
        println!("  ファームウェア {text}");
        let number = text
            .trim_start_matches('v')
            .split('-')
            .next()
            .unwrap_or_default();
        let number: Vec<u32> = number.split('.').filter_map(|n| n.parse().ok()).collect();
        if !(vec![1, 1, 6]..=vec![1, 3, 0]).contains(&number) && number != [1, 3, 3] {
            println!("  確認済みの範囲の版ではないので、ここまでにします");
            continue;
        }
        let mut requests = vec![vec![0x11], vec![0xa3], vec![0x01]];
        requests.extend(
            [0x31, 0x21, 0x20, 0x0d, 0x36, 0x3c, 0x0b, 0x2a, 0x33].map(|sub| vec![0xa7, sub]),
        );
        if number >= vec![1, 3, 0] {
            requests.extend([vec![0xa7, 0x35], vec![0xa7, 0x3a]]);
        }
        requests.extend((0..5).map(|stage| vec![0xa7, 0x24, stage]));
        for layer in 0..9u8 {
            requests.push(vec![0xa7, 0x38, layer]);
            requests.push(vec![0x12, 0, layer * 14, 14]);
            requests.extend((0..2).map(|direction| vec![0x14, layer, 0, direction]));
        }
        for layer in 0..9u8 {
            requests.extend((0..7).map(|column| vec![0xa7, 0x26, layer, 0, column]));
        }
        requests.extend((0..30).map(|index| vec![0xa7, 0x28, index]));
        let limit = std::env::args().nth(1).and_then(|n| n.parse().ok());
        for request in requests.into_iter().take(limit.unwrap_or(usize::MAX)) {
            let hex = |b: &[u8]| {
                b.iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            match ask(&mut channel, &request)? {
                Some(r) => println!("  {:14} {}", hex(&request), hex(&r[..20])),
                None => println!("  {:14} 応答なし", hex(&request)),
            }
        }
    }
    Ok(())
}
