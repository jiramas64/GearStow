//! マウスを待っては割り当てる、常駐の本体。

use crate::config::Config;
use crate::engine::{Engine, Output};
use crate::{output, stop};
use gearstow_core::Error;
use gearstow_core::logitech::buttons::{ButtonEvent, ButtonMouse};
use std::fmt;
use std::fs::{File, TryLockError};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// 終了の合図などを確かめる間隔。
const TICK: Duration = Duration::from_millis(250);
const RETRY: Duration = Duration::from_secs(3);
/// 通知を取りこぼしても、いずれ設定し直せるようにする。
const CHECK_INTERVAL: Duration = Duration::from_secs(300);
/// 元に戻すとき、休止中のマウスが動かされるのを待つ時間。
const RESTORE_PATIENCE: Duration = Duration::from_secs(20);
/// これ以上間が空いたら、PC がスリープしていたと見なす。
const SUSPENDED: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// 割り当て中。
    Active {
        mouse: String,
    },
    /// マウスが見つからない。
    Disconnected,
    Asleep,
    Paused,
    /// 使える設定が無い。
    NoConfig,
    /// マウスを元に戻したいが、休止中で届かない。
    NeedsMotion,
    /// 続けて試している。
    Trouble(String),
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Active { mouse } => write!(f, "{mouse} の割り当て中"),
            Self::Disconnected => f.write_str("マウスの接続を待っています"),
            Self::Asleep => f.write_str("マウスが休止中です。動かすと始まります"),
            Self::Paused => f.write_str("一時停止中"),
            Self::NoConfig => f.write_str("設定ファイルを直して、読み直してください"),
            Self::NeedsMotion => f.write_str("マウスを元に戻すため、マウスを少し動かしてください"),
            Self::Trouble(e) => write!(f, "{e} (続けて試します)"),
        }
    }
}

impl From<Error> for Status {
    fn from(e: Error) -> Self {
        match e {
            Error::NotFound | Error::Hid(_) => Self::Disconnected,
            Error::Asleep => Self::Asleep,
            e => Self::Trouble(e.to_string()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Wanted {
    paused: bool,
    config: Option<Config>,
}

/// 動いている [`serve`] への指示。
#[derive(Debug, Default)]
pub struct Control(Mutex<Wanted>);

impl Control {
    pub fn new(config: Option<Config>) -> Self {
        Self(Mutex::new(Wanted {
            paused: false,
            config,
        }))
    }

    fn wanted(&self) -> MutexGuard<'_, Wanted> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_config(&self, config: Config) {
        self.wanted().config = Some(config);
    }

    pub fn is_paused(&self) -> bool {
        self.wanted().paused
    }

    pub fn set_paused(&self, paused: bool) {
        self.wanted().paused = paused;
    }
}

/// 二重に動かすと、1 回の操作が 2 回送られてしまう。返り値を持っている間だけ有効。
pub fn single_instance() -> Result<File, String> {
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

/// 終了の合図があるまで動く。`report` には、状態が変わるたびに知らせる。
///
/// `Err` は、マウスを元に戻せないまま終わったとき。
pub fn serve(control: &Control, report: &dyn Fn(&Status)) -> Result<(), String> {
    let mut last = None;
    let mut report = |status: Status| {
        // 待っている間、同じことを何度も知らせない
        if last.as_ref() != Some(&status) {
            report(&status);
            last = Some(status);
        }
    };
    // 元に戻せないまま残っているかもしれない
    let mut dirty = None;
    loop {
        let wanted = control.wanted().clone();
        let active = wanted.config.as_ref().filter(|_| !wanted.paused);
        if stop::requested() {
            return dirty.map_or(Ok(()), |e| {
                Err(format!(
                    "マウスを元の状態に戻せていないかもしれません ({e})。\
                     ボタンが効かなければ、マウスの電源を入れ直してください"
                ))
            });
        }
        let Some(config) = active else {
            if dirty.is_some() {
                match ButtonMouse::find().and_then(|mut m| restore(&mut m, &mut report)) {
                    Ok(()) => dirty = None,
                    Err(e) => {
                        report(e.into());
                        pause(RETRY);
                        continue;
                    }
                }
            }
            report(if wanted.paused {
                Status::Paused
            } else {
                Status::NoConfig
            });
            std::thread::sleep(TICK);
            continue;
        };
        let result = ButtonMouse::find().and_then(|mut mouse| {
            dirty = Some("途中で終わりました".into());
            let mut engine = Engine::new(config.clone());
            let result = attend(&mut mouse, &wanted, control, &mut engine, &mut report);
            // 押したままの動作は、マウスを元に戻すのを待たずに離す
            send(&engine.reset());
            result.and_then(|()| restore(&mut mouse, &mut report))
        });
        match result {
            Ok(()) => dirty = None,
            Err(e) => {
                if dirty.is_some() {
                    dirty = Some(e.to_string());
                }
                if !stop::requested() {
                    report(e.into());
                    pause(RETRY);
                }
            }
        }
    }
}

/// マウスの操作を受け取り続ける。`Ok` で戻るのは、終了や設定の変更の指示があったとき。
fn attend(
    mouse: &mut ButtonMouse,
    wanted: &Wanted,
    control: &Control,
    engine: &mut Engine,
    report: &mut dyn FnMut(Status),
) -> Result<(), Error> {
    let deliveries = wanted
        .config
        .as_ref()
        .map_or_else(Vec::new, Config::deliveries);
    let active = Status::Active {
        mouse: mouse.name().to_owned(),
    };
    mouse.apply(&deliveries)?;
    report(active.clone());
    let mut checked = Instant::now();
    let mut woke = Instant::now();
    while !stop::requested() && *control.wanted() == *wanted {
        let event = mouse.next_event(TICK)?;
        let suspended = woke.elapsed() > SUSPENDED;
        woke = Instant::now();
        let outputs = match event {
            Some(ButtonEvent::Held(buttons)) => engine.held(&buttons),
            Some(ButtonEvent::Motion { x, y }) => engine.moved(x, y),
            Some(ButtonEvent::Reconnected) => {
                send(&engine.reset());
                mouse.apply(&deliveries)?;
                checked = Instant::now();
                continue;
            }
            // 通信の間は操作を取りこぼすので、何も押していないときだけ確かめる
            None if engine.is_idle() && (suspended || checked.elapsed() > CHECK_INTERVAL) => {
                checked = Instant::now();
                match mouse.is_applied(&deliveries) {
                    // 休止中や、ほかのソフトが使用中。次の機会に確かめる
                    Ok(true) | Err(Error::Asleep | Error::Timeout(_) | Error::Busy) => {}
                    Ok(false) => mouse.apply(&deliveries)?,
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

fn restore(mouse: &mut ButtonMouse, report: &mut dyn FnMut(Status)) -> Result<(), Error> {
    let start = Instant::now();
    loop {
        match mouse.restore() {
            Err(Error::Asleep | Error::Timeout(_)) if start.elapsed() < RESTORE_PATIENCE => {
                report(Status::NeedsMotion);
                std::thread::sleep(TICK);
            }
            result => return result,
        }
    }
}

fn pause(duration: Duration) {
    let until = Instant::now() + duration;
    while Instant::now() < until && !stop::requested() {
        std::thread::sleep(TICK);
    }
}

/// 送れなくても常駐は続ける。
fn send(outputs: &[Output]) {
    if let Err(e) = output::send(outputs) {
        eprintln!("{e}");
    }
}
