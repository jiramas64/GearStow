//! 実機で確かめていないキーボードへの書き込みの許可。
//!
//! 元の設定の控えがあることを、そのまま許可の印にする。控えを取らずに
//! 書き込めるようになることは無い。

use crate::keyboard::{Backup, KeyTrigger, Travel};
use crate::model::DeviceInfo;
use crate::{Error, Result};
use std::path::{Path, PathBuf};

/// 控えを置くフォルダーの名前。2 つ目は改名前のもので、読むだけ。
const APP_NAMES: [&str; 2] = ["GearStow", "RustPulsar"];

/// 利用者ごとの設定を置く場所。
fn config_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))
    }
}

/// 保存済みの控え。
fn find(base: &Path, info: &DeviceInfo) -> Option<PathBuf> {
    let name = file_name(info)?;
    APP_NAMES
        .iter()
        .map(|app| base.join(app).join("beta").join(&name))
        .find(|path| path.is_file())
}

/// 単位はファームウェアの版で決まるので、版が変わったら確認からやり直す。
fn file_name(info: &DeviceInfo) -> Option<String> {
    Some(format!(
        "{:04x}-{}-{}.json",
        info.vid,
        info.model_id.as_deref()?,
        info.firmware.as_deref()?
    ))
}

pub(crate) fn is_enabled(info: &DeviceInfo) -> bool {
    config_dir().is_some_and(|base| find(&base, info).is_some())
}

/// 控えを保存し、その場所を返す。
pub(crate) fn enable(info: &DeviceInfo, keys: Vec<KeyTrigger>) -> Result<PathBuf> {
    let base = config_dir().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "設定の保存先が見つかりません")
    })?;
    save(&base, info, keys)
}

fn save(base: &Path, info: &DeviceInfo, keys: Vec<KeyTrigger>) -> Result<PathBuf> {
    check(&keys)?;
    let name = file_name(info).ok_or(Error::Unverified)?;
    // 変更後の設定で、元の控えを上書きしない
    if let Some(path) = find(base, info) {
        return Ok(path);
    }
    let dir = base.join(APP_NAMES[0]).join("beta");
    let path = dir.join(&name);
    std::fs::create_dir_all(&dir)?;
    let text =
        serde_json::to_string_pretty(&Backup::new(info, keys)).map_err(std::io::Error::from)?;
    // 書きかけのファイルが許可の印にならないよう、書き終えてから名前を付ける
    let partial = dir.join(format!("{name}.tmp"));
    std::fs::write(&partial, text)?;
    std::fs::rename(&partial, &path)?;
    Ok(path)
}

/// 単位や表の並びの推定が外れていると、スイッチとしてありえない値になる。
fn check(keys: &[KeyTrigger]) -> Result<()> {
    let plausible = |k: &KeyTrigger| {
        let s = &k.settings;
        let within = |v: Travel, min, max| (min..=max).contains(&v.0);
        within(s.actuation, 50, 4500)
            && within(s.release, 0, 4500)
            && within(s.rapid_press, 0, 4000)
            && within(s.rapid_release, 0, 4000)
            && within(s.bottom_deadzone, 0, 2000)
    };
    if keys.is_empty() {
        return Err(Error::Invalid("キーの設定を読み取れませんでした".into()));
    }
    match keys.iter().find(|k| !plausible(k)) {
        None => Ok(()),
        Some(k) => Err(Error::Invalid(format!(
            "キー {} の値がスイッチの深さとして不自然です。この機種では正しく読めていない可能性があるため、書き込みは有効にできません",
            k.name
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyboard::{KeyMode, TriggerSettings};
    use crate::model::{Access, Connection};

    fn key(actuation: u32) -> KeyTrigger {
        KeyTrigger {
            position: 9,
            name: "a".into(),
            settings: TriggerSettings {
                mode: KeyMode::Normal,
                actuation: Travel(actuation),
                release: Travel(actuation),
                rapid_trigger: false,
                rapid_press: Travel(500),
                rapid_release: Travel(500),
                bottom_deadzone: Travel(0),
            },
        }
    }

    #[test]
    fn keeps_the_first_backup() {
        let dir = std::env::temp_dir().join(format!("gearstow-beta-{}", std::process::id()));
        let info = DeviceInfo {
            name: "test".into(),
            vid: 0x3151,
            pid: 0x5030,
            connection: Connection::Wired,
            firmware: Some("3.06".into()),
            model_id: Some("2743".into()),
            access: Access::Locked,
            beta: true,
        };
        // 単位を 10 倍に取り違えたような値では、控えも作らない
        assert!(save(&dir, &info, vec![key(20000)]).is_err());
        assert!(save(&dir, &info, vec![]).is_err());
        assert!(!dir.exists());

        let path = save(&dir, &info, vec![key(2000)]).unwrap();
        assert!(path.ends_with("3151-2743-3.06.json"));
        assert_eq!(save(&dir, &info, vec![key(1000)]).unwrap(), path);
        let text = std::fs::read_to_string(&path).unwrap();
        let backup: Backup = serde_json::from_str(&text).unwrap();
        assert_eq!(backup.keys, [key(2000)]);
        let beta = path.parent().unwrap();
        assert_eq!(std::fs::read_dir(beta).unwrap().count(), 1);

        // 改名前の場所にある控えも、そのまま許可の印になる
        std::fs::rename(dir.join("GearStow"), dir.join("RustPulsar")).unwrap();
        let old = find(&dir, &info).unwrap();
        assert!(old.starts_with(dir.join("RustPulsar")));
        assert_eq!(save(&dir, &info, vec![key(1000)]).unwrap(), old);
        assert!(!dir.join("GearStow").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
