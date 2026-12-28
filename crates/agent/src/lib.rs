//! 常駐ツールの本体。コマンド版 (`gearstow-agent`) と、通知領域に入る
//! `gearstow-tray` の両方が使う。

pub mod autostart;
pub mod config;
mod engine;
mod output;
pub mod service;
pub mod stop;

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
