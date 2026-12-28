//! 常駐ツールのコマンド版。動いている間だけ、ボタンの割り当てを変える。

use clap::{Parser, Subcommand};
use gearstow_agent::config::{self, Config};
use gearstow_agent::service::{self, Control};
use gearstow_agent::stop;
use gearstow_core::logitech::buttons::ButtonMouse;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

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
            let _instance = service::single_instance()?;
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
            let _instance = service::single_instance()?;
            stop::listen().map_err(|e| e.to_string())?;
            show(&config);
            println!("Ctrl+C で終了します");
            let control = Control::new(Some(config));
            let result = service::serve(&control, &|status| println!("{status}"));
            stop::finish();
            if result.is_ok() {
                println!("終了しました。マウスは元の状態です");
            }
            result
        }
    }
}

fn init(path: &Path) -> Result<(), String> {
    Config::create_sample(path).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => format!("すでにあります: {}", path.display()),
        _ => format!("{} を作れません: {e}", path.display()),
    })?;
    println!("見本を作りました: {}", path.display());
    Ok(())
}

fn show(config: &Config) {
    for line in config.describe() {
        println!("  {line}");
    }
}
