//! Keychron Nape Pro (トラックボール)。
//! 詳細は docs/protocol-nape.md。

pub mod keycodes;

use crate::driver::{Device, Driver, Mouse};
use crate::hid::{Channel, HidChannel, HidInterface};
use crate::model::{
    Access, Assignment, Battery, Capabilities, Connection, DeviceInfo, DpiSettings, DpiStage,
    Layer, LayerChange, LayerMap, Settings,
};
use crate::{Error, Result};
use std::time::{Duration, Instant};

const VID: u16 = 0x3434;
/// USB で直結したとき。無線の受信機 (d026) は扱わない。ほかの製品もつながり、
/// ここで使う読み取りの番号が、それらでは書き込みの命令になっている。
const PID: u16 = 0x0440;
const USAGE_PAGE: u16 = 0xff60;
const USAGE: u16 = 0x61;

const PAYLOAD: usize = 32;
const LAYERS: usize = 9;
const DPI_STAGES: u8 = 5;
const REPLY_TIMEOUT: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 500 });
const ATTEMPTS: usize = 2;

/// 実機で読み書きを確かめた版。間の版も、前後で命令が同じなので受け付ける。
const VERIFIED: [[u32; 3]; 2] = [[1, 2, 3], [1, 3, 3]];

/// 本体が返す並び順。
const BUTTONS: [(&str, &str); 7] = [
    ("03", "ボタン 03"),
    ("04", "ボタン 04"),
    ("01", "ボタン 01"),
    ("02", "ボタン 02"),
    ("m1", "ボタン M1"),
    ("m2", "ボタン M2"),
    ("press", "ダイヤルを押す"),
];
const DIAL: [(&str, &str); 2] = [("ccw", "ダイヤルを左に回す"), ("cw", "ダイヤルを右に回す")];

/// 番号とビットの両方がこの順。
const POLLING_RATES: [u32; 7] = [8000, 4000, 2000, 1000, 500, 250, 125];

// 公式ドライバーで選べる範囲。本体は範囲を確かめずに受け取る
const DPI_MIN: u32 = 400;
const DPI_MAX: u32 = 4000;
const DPI_STEP: u32 = 50;

pub struct NapeDriver;

impl Driver for NapeDriver {
    fn id(&self) -> &'static str {
        "keychron"
    }

    fn detect(&self, interfaces: &[HidInterface]) -> Vec<Device> {
        interfaces
            .iter()
            .filter(|i| (i.vid, i.pid, i.usage_page, i.usage) == (VID, PID, USAGE_PAGE, USAGE))
            .map(|i| Device {
                driver: &NapeDriver,
                name: NAME.into(),
                interfaces: vec![i.clone()],
                index: 0,
            })
            .collect()
    }

    fn open(&self, device: &Device) -> Result<Box<dyn Mouse>> {
        let interface = device.interfaces.first().ok_or(Error::NotFound)?;
        let channel = Box::new(HidChannel::open(interface)?);
        Ok(Box::new(Nape::connect(channel)?))
    }
}

const NAME: &str = "Keychron Nape Pro";

/// 公式ドライバーの画面での呼び名。本体の 0 番は画面に出ず、1 番が「0」になる。
fn layer_name(index: usize) -> String {
    match index.checked_sub(1) {
        None => "ベース".into(),
        Some(n) => format!("レイヤー {n}"),
    }
}

/// 読み取りの命令。
#[derive(Clone, Copy)]
enum Query {
    Firmware,
    LayerCount,
    ActiveLayer,
    Buttons { layer: u8 },
    Dial { layer: u8, direction: u8 },
    ActiveDpi,
    Dpi { stage: u8 },
    Polling,
    Battery,
    Orientation { layer: u8 },
    TapHold { layer: u8, button: u8 },
}

impl Query {
    /// 命令と、そのうち応答の先頭にそのまま返ってくる長さ。
    fn encode(self) -> (Vec<u8>, usize) {
        match self {
            Query::Firmware => (vec![0xa1], 1),
            Query::LayerCount => (vec![0x11], 1),
            Query::ActiveLayer => (vec![0xa3], 1),
            Query::Buttons { layer } => (vec![0x12, 0, layer * 14, 14], 4),
            Query::Dial { layer, direction } => (vec![0x14, layer, 0, direction], 4),
            Query::ActiveDpi => (vec![0xa7, 0x21], 2),
            Query::Dpi { stage } => (vec![0xa7, 0x24, stage], 2),
            Query::Polling => (vec![0xa7, 0x0d], 2),
            Query::Battery => (vec![0xa7, 0x31], 2),
            Query::Orientation { layer } => (vec![0xa7, 0x38, layer], 2),
            Query::TapHold { layer, button } => (vec![0xa7, 0x26, layer, 0, button], 5),
        }
    }
}

/// 設定を変える命令。これ以外の書き込みを送る手段は無い。
#[derive(Clone, Copy)]
enum Command {
    SetDpi {
        stage: u8,
        dpi: u16,
    },
    SelectDpi {
        stage: u8,
    },
    /// `other` は無線側の番号。いまの値をそのまま渡す
    SetPolling {
        rate: u8,
        other: u8,
    },
    SetOrientation {
        layer: u8,
        angle: u8,
    },
    SetButton {
        layer: u8,
        button: u8,
        code: u16,
    },
    SetDial {
        layer: u8,
        direction: u8,
        code: u16,
    },
}

impl Command {
    /// 命令と、応答を見分けるための長さ。
    fn encode(self) -> (Vec<u8>, usize) {
        match self {
            Command::SetDpi { stage, dpi } => {
                let [low, high] = dpi.to_le_bytes();
                (vec![0xa7, 0x23, stage, low, high], 2)
            }
            Command::SelectDpi { stage } => (vec![0xa7, 0x22, stage], 2),
            Command::SetPolling { rate, other } => (vec![0xa7, 0x0e, rate, other], 2),
            Command::SetOrientation { layer, angle } => (vec![0xa7, 0x39, layer, angle], 2),
            Command::SetButton {
                layer,
                button,
                code,
            } => {
                let [high, low] = code.to_be_bytes();
                (vec![0x05, layer, 0, button, high, low], 1)
            }
            Command::SetDial {
                layer,
                direction,
                code,
            } => {
                let [high, low] = code.to_be_bytes();
                (vec![0x15, layer, 0, direction, high, low], 1)
            }
        }
    }
}

struct Nape {
    channel: Box<dyn Channel>,
    info: DeviceInfo,
    caps: Capabilities,
}

type Reply = [u8; PAYLOAD];

fn ask(channel: &mut dyn Channel, query: Query) -> Result<Reply> {
    let (request, echoed) = query.encode();
    for _ in 0..ATTEMPTS {
        if let Some(reply) = exchange(channel, &request, echoed)? {
            return Ok(reply);
        }
    }
    Err(Error::Timeout(request[0]))
}

/// 1 度だけ送って応答を待つ。時間切れなら `None`。
fn exchange(channel: &mut dyn Channel, request: &[u8], echoed: usize) -> Result<Option<Reply>> {
    // 先頭の 0 は「レポート ID なし」の印
    let mut report = [0u8; PAYLOAD + 1];
    report[1..=request.len()].copy_from_slice(request);
    let mut buf = [0u8; 64];
    // 前回の遅れてきた応答を捨てる
    while channel.read(&mut buf, Duration::ZERO)?.is_some() {}
    channel.write(&report)?;
    let deadline = Instant::now() + REPLY_TIMEOUT;
    while Instant::now() < deadline {
        let Some(n) = channel.read(&mut buf, Duration::from_millis(10))? else {
            continue;
        };
        // 状態の通知が割り込むことがある
        if n >= PAYLOAD && buf.starts_with(&request[..echoed]) {
            let mut reply = [0; PAYLOAD];
            reply.copy_from_slice(&buf[..PAYLOAD]);
            return Ok(Some(reply));
        }
    }
    Ok(None)
}

/// 「v1.2.3-ZK Jun  3 2026 17:59:21」の先頭の版。
fn parse_version(text: &str) -> Option<[u32; 3]> {
    let number = text.split(' ').next()?.strip_prefix('v')?;
    let number = number.strip_suffix("-ZK")?;
    let parts: Vec<u32> = number.split('.').map_while(|n| n.parse().ok()).collect();
    parts.try_into().ok()
}

impl Nape {
    fn connect(mut channel: Box<dyn Channel>) -> Result<Self> {
        let reply = ask(&mut *channel, Query::Firmware)?;
        let text = String::from_utf8_lossy(&reply[1..]);
        let text = text.trim_end_matches('\0');
        let firmware = text.split(' ').next().unwrap_or_default().to_owned();
        let version = parse_version(text);
        let unknown = || Error::UnknownModel(format!("{NAME} ファームウェア {firmware}"));
        // 版が変わると命令の意味も変わりうるので、知らない版にはこれ以上送らない
        let version = version
            .filter(|v| (VERIFIED[0]..=VERIFIED[1]).contains(v))
            .ok_or_else(unknown)?;
        if usize::from(ask(&mut *channel, Query::LayerCount)?[1]) != LAYERS {
            return Err(unknown());
        }
        let polling_rates = parse_polling(&ask(&mut *channel, Query::Polling)?).0;
        Ok(Self {
            channel,
            info: DeviceInfo {
                name: NAME.into(),
                vid: VID,
                pid: PID,
                connection: Connection::Wired,
                firmware: Some(firmware.trim_start_matches('v').into()),
                model_id: Some("nape-pro".into()),
                access: Access::Full,
                beta: !VERIFIED.contains(&version),
            },
            caps: Capabilities {
                profiles: 1,
                link_max_polling: polling_rates.last().copied().unwrap_or(1000),
                polling_rates,
                max_dpi_stages: DPI_STAGES.into(),
                fixed_dpi_stages: true,
                dpi_min: DPI_MIN,
                dpi_max: DPI_MAX,
                dpi_step: DPI_STEP,
                ..Default::default()
            },
        })
    }

    fn ask(&mut self, query: Query) -> Result<Reply> {
        ask(&mut *self.channel, query)
    }

    /// 送り直さない。応答が無くても、書けたかどうかは呼び出し側が読み戻して決める。
    fn command(&mut self, command: Command) -> Result<()> {
        let (request, echoed) = command.encode();
        exchange(&mut *self.channel, &request, echoed)?;
        Ok(())
    }

    fn describe(&mut self, layer: u8, button: u8, code: u16) -> Result<String> {
        if code != keycodes::TAP_HOLD {
            return Ok(keycodes::describe(code));
        }
        let r = self.ask(Query::TapHold { layer, button })?;
        let tap = keycodes::describe(u16::from_le_bytes([r[5], r[6]]));
        let hold = keycodes::describe(u16::from_le_bytes([r[7], r[8]]));
        Ok(format!("短押し: {tap} / 長押し: {hold}"))
    }

    fn read_layer(&mut self, layer: u8) -> Result<Layer> {
        let orientation = u16::from(self.ask(Query::Orientation { layer })?[2]) * 45;
        let mut assignments = Vec::new();
        let codes = self.ask(Query::Buttons { layer })?;
        let codes = codes[4..18].as_chunks::<2>().0;
        for (button, ((id, name), &code)) in BUTTONS.iter().zip(codes).enumerate() {
            let code = u16::from_be_bytes(code);
            assignments.push(Assignment {
                id: (*id).into(),
                control: (*name).into(),
                code,
                action: self.describe(layer, button as u8, code)?,
            });
        }
        // 本体の表示と同じ 01 → 04 の順にする
        assignments[..4].rotate_left(2);
        for (direction, (id, name)) in (0..).zip(DIAL) {
            let r = self.ask(Query::Dial { layer, direction })?;
            let code = u16::from_be_bytes([r[4], r[5]]);
            assignments.push(Assignment {
                id: id.into(),
                control: name.into(),
                code,
                action: keycodes::describe(code),
            });
        }
        Ok(Layer {
            name: layer_name(layer.into()),
            orientation,
            assignments,
        })
    }
}

/// (選べる値、いまの値)。ビットと番号は同じ並びで、0 が 8000 Hz。
fn parse_polling(r: &Reply) -> (Vec<u32>, Option<u32>) {
    let available = (0..POLLING_RATES.len())
        .rev()
        .filter(|bit| r[5] >> bit & 1 != 0)
        .map(|bit| POLLING_RATES[bit])
        .collect();
    (available, POLLING_RATES.get(usize::from(r[6])).copied())
}

/// 書く前に、送ってよい値かどうかを確かめる。
fn check_settings(wanted: &Settings, current: &Settings, rates: &[u32]) -> Result<()> {
    let others = Settings {
        polling_hz: None,
        dpi: None,
        ..wanted.clone()
    };
    if others != Settings::default() {
        return Err(Error::Unsupported("DPI とポーリングレート以外の項目"));
    }
    if let Some(hz) = wanted.polling_hz
        && wanted.polling_hz != current.polling_hz
        && !rates.contains(&hz)
    {
        return Err(Error::Invalid(format!(
            "選べるポーリングレートは {rates:?} Hz です"
        )));
    }
    let Some(dpi) = &wanted.dpi else {
        return Ok(());
    };
    let Some(now) = &current.dpi else {
        return Err(Error::Unsupported("DPI"));
    };
    if dpi.stages.len() != now.stages.len() {
        return Err(Error::Invalid(format!(
            "この機種の DPI は {} 段で固定です",
            now.stages.len()
        )));
    }
    if dpi.active >= dpi.stages.len() {
        return Err(Error::Invalid(format!(
            "使用する DPI は 1〜{} 段目です",
            dpi.stages.len()
        )));
    }
    for (stage, now) in dpi.stages.iter().zip(&now.stages) {
        if stage.color.is_some() {
            return Err(Error::Unsupported("DPI の色"));
        }
        let ok = (DPI_MIN..=DPI_MAX).contains(&stage.dpi) && stage.dpi.is_multiple_of(DPI_STEP);
        if stage != now && !ok {
            return Err(Error::Invalid(format!(
                "DPI は {DPI_MIN}〜{DPI_MAX} の {DPI_STEP} 刻みです"
            )));
        }
    }
    Ok(())
}

/// `map` に変更を加え、送る命令とその項目の名前を返す。書く必要のない項目は除く。
fn plan_layers(map: &mut LayerMap, changes: &[LayerChange]) -> Result<Vec<(String, Command)>> {
    let has_left = |map: &LayerMap| {
        let layer = map.layers.get(map.active);
        layer.is_some_and(|l| {
            let mut codes = l.assignments.iter().map(|a| a.code);
            codes.any(|c| c == keycodes::LEFT_CLICK)
        })
    };
    let had_left = has_left(map);
    let mut plan = Vec::new();
    for change in changes {
        let (LayerChange::Orientation { layer: index, .. }
        | LayerChange::Assign { layer: index, .. }) = change;
        let layer = map
            .layers
            .get_mut(*index)
            .ok_or_else(|| Error::Invalid("そのレイヤーはありません".into()))?;
        let number = *index as u8;
        match change {
            LayerChange::Orientation { degrees, .. } => {
                if *degrees >= 360 || !degrees.is_multiple_of(45) {
                    return Err(Error::Invalid("向きは 0〜315 の 45 刻みです".into()));
                }
                if layer.orientation != *degrees {
                    layer.orientation = *degrees;
                    let command = Command::SetOrientation {
                        layer: number,
                        angle: (degrees / 45) as u8,
                    };
                    plan.push((format!("{} の向き", layer.name), command));
                }
            }
            LayerChange::Assign { control, code, .. } => {
                let found = layer.assignments.iter_mut().find(|a| a.id == *control);
                let slot =
                    found.ok_or_else(|| Error::Invalid(format!("{control} はありません")))?;
                if slot.code == *code {
                    continue;
                }
                if !keycodes::is_assignable(control, *code) {
                    return Err(Error::Invalid(format!(
                        "{} には {} を割り当てられません",
                        slot.control,
                        keycodes::describe(*code)
                    )));
                }
                slot.code = *code;
                let position =
                    |list: &[(&str, &str)]| list.iter().position(|(id, _)| id == control);
                let command = match (position(&BUTTONS), position(&DIAL)) {
                    (Some(button), _) => Command::SetButton {
                        layer: number,
                        button: button as u8,
                        code: *code,
                    },
                    (_, direction) => Command::SetDial {
                        layer: number,
                        direction: direction.ok_or(Error::NotFound)? as u8,
                        code: *code,
                    },
                };
                plan.push((format!("{} の{}", layer.name, slot.control), command));
            }
        }
    }
    if had_left && !has_left(map) {
        return Err(Error::Invalid(
            "使用中のレイヤーから左クリックが無くなるため、変更できません".into(),
        ));
    }
    Ok(plan)
}

/// 割り当ての番号と向きだけを比べ、違っている項目の名前を返す。
fn first_difference(wanted: &LayerMap, actual: &LayerMap) -> Option<String> {
    for (w, a) in wanted.layers.iter().zip(&actual.layers) {
        if w.orientation != a.orientation {
            return Some(format!("{} の向き", w.name));
        }
        let mut pairs = w.assignments.iter().zip(&a.assignments);
        if let Some((w_slot, _)) = pairs.find(|(w, a)| w.code != a.code) {
            return Some(format!("{} の{}", w.name, w_slot.control));
        }
    }
    None
}

impl Mouse for Nape {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn capabilities(&self) -> &Capabilities {
        &self.caps
    }

    fn battery(&mut self) -> Result<Battery> {
        let r = self.ask(Query::Battery)?;
        Ok(Battery {
            percent: r[2].min(100),
            charging: r[3] != 0,
            millivolts: None,
        })
    }

    fn active_profile(&mut self) -> Result<u8> {
        Ok(0)
    }

    fn set_active_profile(&mut self, _: u8) -> Result<()> {
        Err(Error::Unsupported("プロファイル"))
    }

    fn read_settings(&mut self, profile: u8) -> Result<Settings> {
        if profile != 0 {
            return Err(Error::Invalid("この機種にプロファイルはありません".into()));
        }
        let active = usize::from(self.ask(Query::ActiveDpi)?[2]);
        let mut stages = Vec::new();
        for stage in 0..DPI_STAGES {
            let r = self.ask(Query::Dpi { stage })?;
            stages.push(DpiStage {
                dpi: u16::from_le_bytes([r[2], r[3]]).into(),
                color: None,
            });
        }
        Ok(Settings {
            polling_hz: parse_polling(&self.ask(Query::Polling)?).1,
            dpi: (active < stages.len()).then_some(DpiSettings { stages, active }),
            ..Default::default()
        })
    }

    fn write_settings(&mut self, profile: u8, settings: &Settings) -> Result<()> {
        let current = self.read_settings(profile)?;
        check_settings(settings, &current, &self.caps.polling_rates)?;
        let mut wanted = current.clone();
        if let (Some(dpi), Some(now)) = (&settings.dpi, &current.dpi)
            && dpi != now
        {
            for (stage, (new, old)) in (0..).zip(dpi.stages.iter().zip(&now.stages)) {
                if new != old {
                    let dpi = new.dpi as u16;
                    self.command(Command::SetDpi { stage, dpi })?;
                }
            }
            // 値を変えただけでは効かないので、段も選び直す
            let stage = dpi.active as u8;
            self.command(Command::SelectDpi { stage })?;
            wanted.dpi = Some(dpi.clone());
        }
        if let Some(hz) = settings.polling_hz
            && settings.polling_hz != current.polling_hz
            && let Some(rate) = POLLING_RATES.iter().position(|r| *r == hz)
        {
            let other = self.ask(Query::Polling)?[11];
            let rate = rate as u8;
            self.command(Command::SetPolling { rate, other })?;
            wanted.polling_hz = Some(hz);
        }
        let after = self.read_settings(profile)?;
        if after.dpi != wanted.dpi {
            return Err(Error::NotStored("DPI".into()));
        }
        if after.polling_hz != wanted.polling_hz {
            return Err(Error::NotStored("ポーリングレート".into()));
        }
        Ok(())
    }

    fn read_layers(&mut self) -> Result<Option<LayerMap>> {
        let active = usize::from(self.ask(Query::ActiveLayer)?[1]);
        let layers = (0..LAYERS as u8)
            .map(|layer| self.read_layer(layer))
            .collect::<Result<_>>()?;
        Ok(Some(LayerMap { active, layers }))
    }

    fn write_layers(&mut self, changes: &[LayerChange]) -> Result<()> {
        let mut wanted = self.read_layers()?.ok_or(Error::NotFound)?;
        let plan = plan_layers(&mut wanted, changes)?;
        if plan.is_empty() {
            return Ok(());
        }
        for (_, command) in plan {
            self.command(command)?;
        }
        // 変えていない項目も含めて確かめる
        let actual = self.read_layers()?.ok_or(Error::NotFound)?;
        match first_difference(&wanted, &actual) {
            Some(item) => Err(Error::NotStored(item)),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    /// 実機 (ファームウェア 1.2.3) と同じ設定を持つ擬似デバイス。
    #[derive(Clone)]
    struct Fake(Arc<Mutex<State>>);

    struct State {
        version: &'static str,
        queue: VecDeque<Vec<u8>>,
        requests: Vec<Vec<u8>>,
        dpi: [u16; 5],
        stage: u8,
        polling: u8,
        orientations: [u8; 9],
        buttons: [[u16; 7]; 9],
        dials: [[u16; 2]; 9],
        /// この命令は応答だけして捨てる
        ignored: Option<u8>,
        /// 設定を変える命令に応答しない (実行はする)
        silent: bool,
    }

    const REAL: &str = "v1.2.3-ZK Jun  3 2026 17:59:21";

    fn fake(version: &'static str) -> Fake {
        let mut buttons = [[0x522a, 0x7e2b, 0xd4, 0x7e2c, 0xd1, 0xd2, 0x522b]; 9];
        buttons[0] = [0x522a, 0, 0xd4, 0, 0xd1, 0xd2, 0x522b];
        buttons[1] = [0x522a, 0x7e2b, 0xd3, 0x5222, 0xd1, 0xd2, 0x522b];
        buttons[2] = [0x0119, 0x0106, 0xd4, 0x7e2c, 0x0435, 0xd2, 0x522b];
        let mut dials = [[0xaa, 0xa9]; 9];
        dials[1] = [0x7e26, 0x7e25];
        Fake(Arc::new(Mutex::new(State {
            version,
            queue: VecDeque::new(),
            requests: Vec::new(),
            dpi: [400, 800, 1600, 3200, 4000],
            stage: 3,
            polling: 3,
            orientations: [0, 2, 0, 0, 0, 0, 0, 0, 0],
            buttons,
            dials,
            ignored: None,
            silent: false,
        })))
    }

    impl State {
        /// 設定を変える命令なら実行する。
        fn execute(&mut self, r: &[u8]) -> bool {
            let command = if r[0] == 0xa7 { r[1] } else { r[0] };
            let keep = self.ignored == Some(command);
            let code = u16::from_be_bytes([r[4], r[5]]);
            let at = |i: usize| usize::from(r[i]);
            match (r[0], r[1]) {
                (0xa7, 0x23) if !keep => self.dpi[at(2)] = u16::from_le_bytes([r[3], r[4]]),
                (0xa7, 0x22) if !keep => self.stage = r[2],
                (0xa7, 0x0e) if !keep => {
                    assert_eq!(r[3], 3, "無線側の値は変えない");
                    self.polling = r[2];
                }
                (0xa7, 0x39) if !keep => self.orientations[at(2)] = r[3],
                (0x05, _) if !keep => self.buttons[at(1)][at(3)] = code,
                (0x15, _) if !keep => self.dials[at(1)][at(3)] = code,
                (0xa7, 0x22 | 0x23 | 0x0e | 0x39) | (0x05 | 0x15, _) => {}
                _ => return false,
            }
            true
        }
    }

    impl Channel for Fake {
        fn write(&mut self, report: &[u8]) -> Result<()> {
            assert_eq!((report.len(), report[0]), (33, 0));
            let mut s = self.0.lock().unwrap();
            let r = &report[1..];
            s.requests.push(r.to_vec());
            if s.execute(r) {
                if !s.silent {
                    let mut reply = r.to_vec();
                    reply[2] = 0;
                    s.queue.push_back(reply);
                }
                return Ok(());
            }
            let body: Vec<u8> = match r[..5] {
                [0xa1, ..] => [&[0xa1], s.version.as_bytes()].concat(),
                [0x11, ..] => vec![0x11, 9],
                [0xa3, ..] => vec![0xa3, 1],
                [0xa7, 0x21, ..] => vec![0xa7, 0x21, s.stage],
                [0xa7, 0x24, stage, ..] => {
                    [[0xa7, 0x24], s.dpi[usize::from(stage)].to_le_bytes()].concat()
                }
                [0xa7, 0x0d, ..] => {
                    let p = s.polling;
                    vec![0xa7, 0x0d, 0, 0xe8, 3, 0x58, p, 0, 0xe8, 3, 0x58, 3]
                }
                [0xa7, 0x31, ..] => vec![0xa7, 0x31, 100, 1],
                [0xa7, 0x38, layer, ..] => {
                    vec![0xa7, 0x38, s.orientations[usize::from(layer)]]
                }
                [0xa7, 0x26, a, b, c] => vec![0xa7, 0x26, a, b, c, 0xd1, 0, 0x22, 0x52],
                [0x12, 0, at, 14, _] => {
                    let codes = s.buttons[usize::from(at / 14)];
                    let codes = codes.iter().flat_map(|c| c.to_be_bytes());
                    [0x12, 0, at, 14].into_iter().chain(codes).collect()
                }
                [0x14, layer, 0, dir, _] => {
                    let code = s.dials[usize::from(layer)][usize::from(dir)];
                    let [a, b] = code.to_be_bytes();
                    vec![0x14, layer, 0, dir, a, b]
                }
                _ => panic!("想定外の命令 {r:02x?}"),
            };
            // 無関係な通知が割り込んでも取り違えないこと
            for mut reply in [vec![0xbc, 1], body] {
                reply.resize(32, 0);
                s.queue.push_back(reply);
            }
            Ok(())
        }

        fn read(&mut self, buf: &mut [u8], _: Duration) -> Result<Option<usize>> {
            Ok(self.0.lock().unwrap().queue.pop_front().map(|r| {
                buf[..r.len()].copy_from_slice(&r);
                r.len()
            }))
        }
    }

    fn connect(fake: &Fake) -> Nape {
        Nape::connect(Box::new(fake.clone())).unwrap()
    }

    /// 設定を変える命令だけを取り出す。
    fn writes(fake: &Fake) -> Vec<Vec<u8>> {
        let s = fake.0.lock().unwrap();
        let is_write =
            |r: &&Vec<u8>| matches!(r[..2], [0xa7, 0x22 | 0x23 | 0x0e | 0x39] | [0x05 | 0x15, _]);
        let found = s.requests.iter().filter(is_write);
        found.map(|r| r[..6].to_vec()).collect()
    }

    fn assign(layer: usize, control: &str, code: u16) -> LayerChange {
        LayerChange::Assign {
            layer,
            control: control.into(),
            code,
        }
    }

    fn want(polling_hz: Option<u32>, stages: &[u32], active: usize) -> Settings {
        Settings {
            polling_hz,
            dpi: (!stages.is_empty()).then(|| DpiSettings {
                stages: stages
                    .iter()
                    .map(|&dpi| DpiStage { dpi, color: None })
                    .collect(),
                active,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn reads_nape_pro() {
        let mut nape = connect(&fake(REAL));
        assert_eq!(nape.info().firmware.as_deref(), Some("1.2.3-ZK"));
        assert!(!nape.info().beta);
        assert_eq!(nape.capabilities().polling_rates, [125, 500, 1000]);
        let battery = nape.battery().unwrap();
        assert_eq!((battery.percent, battery.charging), (100, true));
        let s = nape.read_settings(0).unwrap();
        assert_eq!(s, want(Some(1000), &[400, 800, 1600, 3200, 4000], 3));

        let map = nape.read_layers().unwrap().unwrap();
        assert_eq!((map.active, map.layers.len()), (1, 9));
        let layer = &map.layers[1];
        assert_eq!((layer.name.as_str(), layer.orientation), ("レイヤー 0", 90));
        let action = |id| {
            let found = layer.assignments.iter().find(|a| a.id == id);
            found.unwrap().action.as_str()
        };
        assert_eq!(layer.assignments[0].control, "ボタン 01");
        assert_eq!(action("01"), "中クリック");
        assert_eq!(action("02"), "レイヤー 1 (押している間)");
        assert_eq!(action("04"), "向きの切替");
        assert_eq!(action("m2"), "右クリック");
        assert_eq!(action("ccw"), "DPI を前の段へ");
    }

    #[test]
    fn reads_tap_hold_only_where_used() {
        let fake = fake(REAL);
        let mut nape = connect(&fake);
        nape.read_layers().unwrap();
        let used = || {
            let s = fake.0.lock().unwrap();
            s.requests.iter().filter(|r| r[..2] == [0xa7, 0x26]).count()
        };
        assert_eq!(used(), 0);
        fake.0.lock().unwrap().buttons[0][4] = 0x7e29;
        let map = nape.read_layers().unwrap().unwrap();
        assert_eq!(used(), 1);
        assert_eq!(
            map.layers[0].assignments[4].action,
            "短押し: 左クリック / 長押し: レイヤー 1 (押している間)"
        );
    }

    #[test]
    fn asks_unknown_firmware_nothing_else() {
        for version in [
            "v1.1.6-ZK Mar  9 2026",
            "v1.3.4-ZK",
            "v1.4.0-ZK",
            "v1.2.3 Jun",
            "1.2.3-ZK",
            "",
        ] {
            let fake = fake(version);
            let result = Nape::connect(Box::new(fake.clone()));
            assert!(matches!(result, Err(Error::UnknownModel(_))), "{version}");
            assert_eq!(fake.0.lock().unwrap().requests.len(), 1);
        }
        assert!(connect(&fake("v1.3.0-ZK")).info().beta);
        let newest = fake("v1.3.3-ZK Nov 10 2026 09:08:33");
        assert!(!connect(&newest).info().beta);
    }

    #[test]
    fn writes_only_changed_settings() {
        let fake = fake(REAL);
        let mut nape = connect(&fake);
        let before = nape.read_settings(0).unwrap();
        nape.write_settings(0, &before).unwrap();
        assert!(writes(&fake).is_empty());

        let wanted = want(Some(500), &[400, 850, 1600, 3200, 4000], 1);
        nape.write_settings(0, &wanted).unwrap();
        assert_eq!(nape.read_settings(0).unwrap(), wanted);
        assert_eq!(
            writes(&fake),
            [
                [0xa7, 0x23, 1, 0x52, 0x03, 0],
                [0xa7, 0x22, 1, 0, 0, 0],
                [0xa7, 0x0e, 4, 3, 0, 0],
            ]
        );
        nape.write_settings(0, &before).unwrap();
        assert_eq!(nape.read_settings(0).unwrap(), before);
    }

    #[test]
    fn writes_only_changed_layer_items() {
        let fake = fake(REAL);
        let mut nape = connect(&fake);
        let before = nape.read_layers().unwrap().unwrap();
        let changes = [
            assign(2, "03", 0x0104),
            assign(2, "04", 0x0106), // 元と同じ
            assign(1, "cw", 0x00d9),
            LayerChange::Orientation {
                layer: 3,
                degrees: 315,
            },
        ];
        nape.write_layers(&changes).unwrap();
        assert_eq!(
            writes(&fake),
            [
                [0x05, 2, 0, 0, 0x01, 0x04],
                [0x15, 1, 0, 1, 0, 0xd9],
                [0xa7, 0x39, 3, 7, 0, 0],
            ]
        );
        // 差分から元に戻せる
        let after = nape.read_layers().unwrap().unwrap();
        let undo = before.changes_from(&after);
        assert_eq!(undo.len(), 3);
        nape.write_layers(&undo).unwrap();
        assert_eq!(nape.read_layers().unwrap().unwrap(), before);
    }

    #[test]
    fn rejects_bad_values_without_writing() {
        let fake = fake(REAL);
        let mut nape = connect(&fake);
        let mut sleep = want(None, &[], 0);
        sleep.sleep_secs = Some(60);
        for bad in [
            want(Some(8000), &[], 0),
            want(None, &[400, 800], 0),
            want(None, &[400, 810, 1600, 3200, 4000], 3),
            want(None, &[350, 800, 1600, 3200, 4000], 3),
            want(None, &[400, 800, 1600, 3200, 4050], 3),
            want(None, &[400, 800, 1600, 3200, 4000], 5),
            sleep,
        ] {
            assert!(nape.write_settings(0, &bad).is_err(), "{bad:?}");
        }
        for bad in [
            assign(9, "01", 0xd1),
            assign(1, "05", 0xd1),
            assign(1, "01", 0x7e00),
            assign(1, "01", 0x7e29),
            assign(1, "01", 0x522b),
            // 使用中のレイヤーの、ただ 1 つの左クリック
            assign(1, "m1", 0xd2),
            LayerChange::Orientation {
                layer: 1,
                degrees: 50,
            },
        ] {
            // 正しい変更と一緒でも、何も書かない
            let changes = [assign(3, "01", 0xd3), bad];
            let result = nape.write_layers(&changes);
            assert!(matches!(result, Err(Error::Invalid(_))), "{changes:?}");
        }
        assert!(writes(&fake).is_empty());
        // 左クリックを別のボタンに移すのは構わない
        nape.write_layers(&[assign(1, "m1", 0xd2), assign(1, "m2", 0xd1)])
            .unwrap();
    }

    #[test]
    fn detects_values_that_were_not_stored() {
        let fake = fake(REAL);
        let mut nape = connect(&fake);
        for (command, polling, dpi) in [(0x0e, Some(500), 800), (0x23, None, 850)] {
            fake.0.lock().unwrap().ignored = Some(command);
            let wanted = want(polling, &[400, dpi, 1600, 3200, 4000], 3);
            let result = nape.write_settings(0, &wanted);
            assert!(matches!(result, Err(Error::NotStored(_))));
        }
        fake.0.lock().unwrap().ignored = Some(0x05);
        let result = nape.write_layers(&[assign(1, "01", 0xd4)]);
        assert!(matches!(result, Err(Error::NotStored(item)) if item == "レイヤー 0 のボタン 01"));

        // 応答が無くても、読み戻して合っていれば成功。送り直しはしない
        let mut s = fake.0.lock().unwrap();
        (s.ignored, s.silent) = (None, true);
        s.requests.clear();
        drop(s);
        nape.write_layers(&[assign(1, "01", 0xd4)]).unwrap();
        assert_eq!(writes(&fake).len(), 1);
    }
}
