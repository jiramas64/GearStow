//! 本体に設定を保存できないマウスのための常駐ツール。
//! 動いている間だけ、ボタンの割り当てを変える。

mod config;
mod engine;
mod output;
mod stop;

use clap::{Parser, Subcommand};
use config::Config;
use engine::Engine;
use gearstow_core::Error;
use gearstow_core::logitech::buttons::{ButtonEvent, ButtonMouse};
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// 終了の合図を確かめる間隔。
const TICK: Duration = Duration::from_millis(250);
const RETRY: Duration = Duration::from_secs(3);
/// 通知を取りこぼしても、いずれ設定し直せるようにする。
const CHECK_INTERVAL: Duration = Duration::from_secs(300);
/// 終了するとき、休止中のマウスが動かされるのを待つ時間。
const RESTORE_PATIENCE: Duration = Duration::from_secs(20);
/// これ以上間が空いたら、PC がスリープしていたと見なす。
const SUSPENDED: Duration = Duration::from_secs(10);

#[derive(Parser)]
#[command(
    version,
    about = "本体に設定を保存できないマウス (Logitech M650) のボタンを割り当て直す常駐ツール",
    after_help = "動いている間だけ有効です。Ctrl+C で終了すると、マウスを元の状態に戻します。"
)]
struct Args {
    /// 設定ファイル (省略時は %APPDATA%\GearStow\agent.json)
    #[arg(long, global = true, value_name = "ファイル")]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// 割り当てを始める (サブコマンド省略時の動作)
    Run,
    /// 設定ファイルの見本を作る。すでにあれば何もしない
    Init,
    /// 設定ファイルに間違いがないか調べる
    Check,
    /// マウスを元の状態に戻す。強制終了のあと、ボタンが効かないときに使う
    Restore,
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("エラー: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Args) -> Result<(), String> {
    let path = || {
        args.config
            .clone()
            .or_else(config::default_path)
            .ok_or_else(|| "--config で設定ファイルを指定してください".to_owned())
    };
    match args.command.unwrap_or(Command::Run) {
        Command::Init => init(&path()?),
        Command::Check => {
            show(&Config::load(&path()?)?);
            Ok(())
        }
        Command::Restore => {
            let _instance = single_instance()?;
            ButtonMouse::find()
                .and_then(|mut mouse| mouse.restore())
                .map_err(|e| e.to_string())?;
            println!("マウスを元の状態に戻しました");
            Ok(())
        }
        Command::Run => {
            if !cfg!(windows) {
                return Err("まだ Windows にしか対応していません".into());
            }
            let path = path()?;
            if !path.exists() {
                return Err(format!(
                    "設定ファイルがありません: {}\ngearstow-agent init で見本を作れます",
                    path.display()
                ));
            }
            let config = Config::load(&path)?;
            let _instance = single_instance()?;
            stop::listen().map_err(|e| e.to_string())?;
            show(&config);
            let result = serve(&config);
            stop::finish();
            result
        }
    }
}

fn init(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Err(format!("すでにあります: {}", path.display()));
    }
    let write = || {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, config::SAMPLE)
    };
    write().map_err(|e| format!("{} を作れません: {e}", path.display()))?;
    println!("見本を作りました: {}", path.display());
    Ok(())
}

fn show(config: &Config) {
    for line in config.describe() {
        println!("  {line}");
    }
}

/// 二重に動かすと、1 回の操作が 2 回送られてしまう。
fn single_instance() -> Result<File, String> {
    let path = std::env::temp_dir().join("gearstow-agent.lock");
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err("常駐ツールはすでに動いています".into()),
        Err(TryLockError::Error(e)) => Err(e.to_string()),
    }
}

/// 終了の合図があるまで、マウスを待っては割り当てる。
fn serve(config: &Config) -> Result<(), String> {
    let mut last = String::new();
    while !stop::requested() {
        let mut engine = Engine::new(config.clone());
        let result = ButtonMouse::find().and_then(|mut mouse| {
            let result = attend(&mut mouse, config, &mut engine, &mut last);
            // 押したままの動作は、マウスを元に戻すのを待たずに離す
            send(&engine.reset());
            if stop::requested() {
                restore(&mut mouse)?;
                println!("マウスを元の状態に戻しました");
            }
            result
        });
        match result {
            Ok(()) => {}
            Err(e) if stop::requested() => {
                return Err(format!(
                    "マウスを元の状態に戻せていないかもしれません ({e})。\
                     ボタンが効かなければ、マウスの電源を入れ直してください"
                ));
            }
            Err(e) => {
                // 待っている間、同じことを何度も書かない
                let message = match e {
                    Error::NotFound | Error::Hid(_) => "マウスの接続を待っています".to_owned(),
                    Error::Asleep => "マウスが休止中です。動かすと始まります".to_owned(),
                    e => format!("{e} (続けて試します)"),
                };
                if message != last {
                    println!("{message}");
                    last = message;
                }
                pause(RETRY);
            }
        }
    }
    Ok(())
}

fn restore(mouse: &mut ButtonMouse) -> Result<(), Error> {
    let start = Instant::now();
    let mut asked = false;
    loop {
        match mouse.restore() {
            Err(Error::Asleep | Error::Timeout(_)) if start.elapsed() < RESTORE_PATIENCE => {
                if !asked {
                    println!("マウスを元に戻すため、マウスを少し動かしてください");
                    asked = true;
                }
                std::thread::sleep(TICK);
            }
            result => return result,
        }
    }
}

fn pause(duration: Duration) {
    let until = Instant::now() + duration;
    while Instant::now() < until && !stop::requested() {
        std::thread::sleep(TICK.min(duration));
    }
}

/// マウスの操作を受け取り続ける。`Ok` で戻るのは終了の合図があったときだけ。
fn attend(
    mouse: &mut ButtonMouse,
    config: &Config,
    engine: &mut Engine,
    last: &mut String,
) -> Result<(), Error> {
    let wanted = config.deliveries();
    mouse.apply(&wanted)?;
    println!("{} の割り当てを始めました (Ctrl+C で終了)", mouse.name());
    last.clear();
    let mut checked = Instant::now();
    let mut woke = Instant::now();
    while !stop::requested() {
        let event = mouse.next_event(TICK)?;
        let suspended = woke.elapsed() > SUSPENDED;
        woke = Instant::now();
        let outputs = match event {
            Some(ButtonEvent::Held(buttons)) => engine.held(&buttons),
            Some(ButtonEvent::Motion { x, y }) => engine.moved(x, y),
            Some(ButtonEvent::Reconnected) => {
                send(&engine.reset());
                mouse.apply(&wanted)?;
                checked = Instant::now();
                println!("つなぎ直しを検知し、割り当て直しました");
                continue;
            }
            // 通信の間は操作を取りこぼすので、何も押していないときだけ確かめる
            None if engine.is_idle() && (suspended || checked.elapsed() > CHECK_INTERVAL) => {
                checked = Instant::now();
                match mouse.is_applied(&wanted) {
                    // 休止中や、ほかのソフトが使用中。次の機会に確かめる
                    Ok(true) | Err(Error::Asleep | Error::Timeout(_) | Error::Busy) => {}
                    Ok(false) => {
                        mouse.apply(&wanted)?;
                        println!("設定が消えていたので、割り当て直しました");
                    }
                    Err(e) => return Err(e),
                }
                continue;
            }
            None => continue,
        };
        send(&outputs);
    }
    Ok(())
}

/// 送れなくても常駐は続ける。
fn send(outputs: &[engine::Output]) {
    if let Err(e) = output::send(outputs) {
        eprintln!("{e}");
    }
}
