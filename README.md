# GearStow

ゲーミングマウスと磁気スイッチキーボードを、ブラウザを使わずに設定するツールです (旧名 RustPulsar)。
設定は機器の本体に保存するので、常駐しません。
Pulsar のマウスを中心に対応しています。
電池残量の確認と設定変更を、CLI (`gearstow`) と GUI (`gearstow-gui`) の両方で行えます。
Logitech G PRO X SUPERLIGHT の DPI とポーリングレートの変更、その他の Logitech マウスの電池残量などの表示もできます。
Keychron Nape Pro (USB 接続) の DPI、ポーリングレート、レイヤーごとの割り当ても変更できます。
磁気スイッチキーボード (Attack Shark R85 HE、MonsGeek FUN60 MAX) のラピッドトリガーなども調整できます。
通信は OS 標準の HID ドライバ経由なので、ドライバのインストールも管理者権限も不要です。

非公式のソフトウェアで、Pulsar、Logitech、Attack Shark などのメーカーとは関係ありません。

## 対応状況

| 段階 | 意味 | 変更 |
|---|---|---|
| 確認済み | 実機で読み書きを確かめた | できる |
| ベータ | 公開資料だけをもとに対応していて、実機では確かめていない。画面に「ベータ」と表示する | マウスはそのままできる。キーボードは、利用者が書き込みを有効にするとできる |
| 表示のみ・未対応 | 変更すると危険か、仕組みが分からない | できない |

### Pulsar

| 接続 | USB ID | 状態 |
|---|---|---|
| X3 CrazyLight (有線) | `3710:3507` | **実機で読み書きとも確認済み** (ファームウェア 3.04) |
| CrazyLight 8K ドングル | `3710:5406` | **X3 CrazyLight の実機で読み書きとも確認済み** |
| X2 CrazyLight / X3 LHD CrazyLight (有線) | `3710:3414` / `3710:3527` | ベータ |
| Xlite V3、X2 V2、X2H、X2A など (有線) | `3554:f507` | 同上 |
| 同 1K ドングル | `3554:f508` | 同上 |
| 同 4K ドングル | `3554:f509` | 同上 |
| Feinmann F01 Noctua Edition (有線 / ドングル) | `3710:7507` / `3710:5504` | ベータ。ファンと省電力のしきい値は変更できない |
| 初期の X2 Wireless の一部 (有線 / ドングル) | `25a7:fa7b` / `25a7:fa7c` | ベータ。Pulsar の機種 ID を返したときだけ変更できる。LED、スリープ、ターボ、DPI ボタンは表示しない |

X3 の CrazyLight ではないモデル (`3710:3409` など) や Xlite V4 は、別方式のプロトコルのため未対応です。

`25a7` は無線チップのメーカーの ID で、他社のマウスにも使われています。そのため、Pulsar ではないマウスが一覧に出ることがあります。

機種 ID を識別できないマウスは自動的に読み取り専用になります (Noctua Edition は USB ID が専用なので、USB ID で識別します)。

### Logitech

機種名、電池残量、DPI、ポーリングレートを表示します。DPI とポーリングレートの変更は、本体メモリの並びを実機で確かめた G PRO X SUPERLIGHT だけで行えます。

| 接続 | USB ID | 状態 |
|---|---|---|
| G PRO X SUPERLIGHT (有線) | `046d:c094` | **実機で読み書きとも確認済み** (ファームウェア MPM 25.02.B0023) |
| 同 LIGHTSPEED レシーバー | `046d:c547` | **実機で読み書きとも確認済み** |
| その他の LIGHTSPEED レシーバー | `046d:c5xx` | 実機未確認。変更できるかどうかは、つながっているマウスで決まる |
| Signature M650 (Logi Bolt レシーバー) | `046d:c548` | **実機で表示を確認済み** (ファームウェア RBM 16.10.B0014)。設定を本体に保存する機能が無いため、変更はできない |
| Logi Bolt のその他のマウス | `046d:c548` | 実機未確認。表示のみ |
| HID++ 2.0 に対応したその他のマウス | `046d:c0xx` | 実機未確認。表示のみ |

- G PRO X SUPERLIGHT 2 など新しい世代は機能の番号が違うため、DPI とポーリングレートは表示されない見込みです
- Logi Bolt レシーバーでは、登録されているマウスがすべて一覧に出ます。Unifying レシーバーでは、1 番目に登録された機器だけを見ます
- Bluetooth 接続には対応していません
- G HUB などのソフトがマウスを制御している間は変更できません
- 工場出荷時に無効のプロファイル (2〜5) は、編集はできますが、使用するプロファイルに選ぶことはできません

### Keychron

| 接続 | USB ID | 状態 |
|---|---|---|
| Nape Pro (USB) | `3434:0440` | **実機で読み書きとも確認済み** (ファームウェア 1.2.3 と 1.3.3)。電源を切っても割り当ては残る。間の版はベータ |

電池残量を表示し、DPI (5 段)、ポーリングレート、レイヤーごとの向きとボタン・ダイヤルの割り当てを表示・変更します。

- 無線の受信機と Bluetooth には対応していません。USB ケーブルでつないでください
- 上記以外のファームウェアでは、命令の意味が違う恐れがあるため何も表示しません
- レイヤーの番号は公式ドライバーに合わせています。「ベース」は公式ドライバーの画面に出ないレイヤーです
- スリープの時間、ボタンの同時押し、短押しと長押しの使い分け、ジェスチャー、マクロの設定には対応していません (すでにある設定はそのまま残ります)
- 意味の分かっている動作だけを割り当てられます。番号の中には、ペアリングなどを始めるものがあるためです
- 使用中のレイヤーから左クリックが無くなる変更は拒否します

### 磁気スイッチキーボード

キーごとの作動点、リリース点、ラピッドトリガー、下のデッドゾーンを表示・変更します。
GUI では「キーボード」の画面で、図の中のキーをクリックかドラッグで選び、まとめて変更できます。設定のファイルへの保存と復元は CLI だけです。

| 機種 | 機種番号 | 状態 |
|---|---|---|
| Attack Shark R85 HE | 3123 | **実機で読み書きとも確認済み** (ファームウェア 5.11)。ケーブルを抜いても設定は残る |
| MonsGeek FUN60 MAX | 2306 | **実機で読み書きとも確認済み** (ファームウェア 3.06)。ケーブルを抜いても設定は残る |

- 公式ドライバーのページを開いたままだと応答が混ざることがあるため、変更するときは閉じてください
- DKS などキーの働き方 (モード) の変更と、キー割り当て、ライティングには対応していません
- 上のデッドゾーンとポーリングレートは、正しく読めているか判断できないため表示しません

#### ベータ対応の機種

同じ方式を使う Akko、MonsGeek、Attack Shark、EPOMAKER などの 443 機種は、ベータ対応です ([一覧](docs/beta-keyboards.md))。
設定はすぐに表示できます。変更するには、次の手順で書き込みを有効にします。

1. 表示された値が、公式ドライバーの表示と同じか確かめる。違っていたら有効にしない
2. GUI の「書き込みを有効にする」を押すか、`gearstow keyboard enable-beta` を実行する
3. まず 1 キーだけ変えて、動作を確かめる

有効にすると、先に元の設定が `%APPDATA%\GearStow\beta` (Linux では `~/.config/GearStow/beta`) に保存されます。戻すときは `gearstow keyboard import` でそのファイルを指定してください。

- 読めた値がスイッチの深さとしてありえない場合は、有効にできません
- ファームウェアが 3.00 より古い機種と、設定の刻みが既知の規則に合わない 10 機種は、表示だけです
- キー配列の図は割り当てから推定するので、実物と違うことがあります

## インストール

配布ファイルは [Releases](https://github.com/jiramas64/GearStow/releases) にあります。どれも 64 ビットの x86 用です。

| 環境 | ファイル | 入れ方 |
|---|---|---|
| Windows 10 / 11 | `GearStow-<版>-windows-x64-setup.exe` | 実行する。管理者権限は不要 |
| 同上 (インストールしない) | `GearStow-<版>-windows-x64.zip` | 展開して `gearstow-gui.exe` を実行する |
| Debian 12 以降、Ubuntu 22.04 以降など | `gearstow_<版>_amd64.deb` | `sudo apt install ./gearstow_<版>_amd64.deb` |
| Arch Linux 系 | `gearstow-<版>-1-x86_64.pkg.tar.zst` | `sudo pacman -U gearstow-<版>-1-x86_64.pkg.tar.zst` |
| その他の Linux | `GearStow-<版>-x86_64.AppImage` | 下記 |

Windows の実行ファイルには署名が無いため、初回に SmartScreen の警告が出ることがあります。

**Linux では、まだ実際の機器で動作を確かめていません。**

AppImage では、機器を使う権限の設定を 1 度だけ手で入れます。deb と Arch のパッケージには含まれています。

```sh
sudo cp 70-gearstow.rules /etc/udev/rules.d/
sudo udevadm control --reload
sudo udevadm trigger --subsystem-match=hidraw

chmod +x GearStow-*.AppImage
./GearStow-*.AppImage                # 画面を開く
./GearStow-*.AppImage cli battery    # コマンドとして使う
```

この設定は、文字入力に使う口を対象から外しています。ほかのプログラムから打鍵を読めるようにはなりません。

## 常駐ツール (試作)

Logitech Signature M650 のように、本体に設定を保存できないマウスのボタンを割り当て直すツールです。
設定ツール (`gearstow`、`gearstow-gui`) とは別のプログラムで、動いている間だけ働きます。
Windows と、Logi Bolt レシーバーにつないだ M650 だけに対応しています。
Windows のインストーラでは、「Logitech M650 のボタンを割り当て直す常駐ツールも入れる」を選ぶと入ります (最初は選ばれていません)。ZIP にも入っています。

普段は `gearstow-tray` を使います。ウィンドウを出さずに動き、通知領域のアイコンから、一時停止、設定ファイルの編集と読み直し、サインイン時の自動起動の切り替え、終了ができます。
初めて起動したときは、見本の設定ファイルを `%APPDATA%\GearStow\agent.json` に作ります。

コマンド版もあります。両方を同時には動かせません。

```powershell
gearstow-agent init      # 設定ファイルの見本を %APPDATA%\GearStow\agent.json に作る
gearstow-agent check     # 設定ファイルに間違いがないか調べる
gearstow-agent           # 割り当てを始める。Ctrl+C で終了
gearstow-agent restore   # 強制終了のあと、ボタンが効かないときに元へ戻す
```

`middle`、`back`、`forward` のボタンごとに、押したときの動作 (`press`) と、押しながらマウスを動かしたときの動作 (`up`、`down`、`left`、`right`) を書きます。
動作の書き方は `gearstow set --button` と同じです (DPI の切替と `raw:` は使えません)。書いていないボタンは普段どおりに動きます。設定を変えたら、メニューの「設定を読み直す」を選ぶか、起動し直してください。

- Logi Options+ とは同時に使わないでください
- 管理者として実行しているアプリには、割り当てた操作が届きません (Windows の制限)

## ビルド

Rust 1.95 以降が必要です。

### Linux

```sh
sudo apt install build-essential pkg-config libudev-dev   # Arch では base-devel
cargo build --release --locked
```

配布用のパッケージは、それぞれの環境で次のように作ります。

```sh
sh packaging/linux/build-deb.sh         # Debian 系。dist/ に deb ができる
sh packaging/linux/build-appimage.sh    # 古い glibc で動かすため Ubuntu 22.04 で作る
cd packaging/arch && makepkg -s         # Arch。GitHub に v<版> のタグがあること
```

### Windows

```powershell
.\build.ps1          # target\release に gearstow.exe と gearstow-gui.exe ができる
.\build.ps1 test     # 引数はそのまま cargo に渡る
```

スクリプトの実行が禁止されている環境では
`powershell -ExecutionPolicy Bypass -File build.ps1` としてください。

Windows の GNU 版 Rust では、素の `cargo build` はリンク用ツールの不足で失敗します。
`build.ps1` が不足分を補います (初回に rustup の `llvm-tools` を追加)。MSVC 版の Rust なら `cargo build --release` でも構いません。

ZIP とインストーラは次のスクリプトで `dist` に作ります。インストーラには [Inno Setup](https://jrsoftware.org/isinfo.php) 6.3 以降が必要です。

```powershell
.\packaging\licenses.ps1          # 依存ライブラリを変えたとき
.\packaging\windows\package.ps1
```

## CLI

```powershell
gearstow                                  # 機種・電池・設定を表示
gearstow battery                          # 電池残量だけ
gearstow battery --json                   # 他のツールと連携する場合
gearstow list                             # 接続中のマウスとキーボードの一覧
gearstow -d 2 battery                     # 複数つないでいるときは番号で選べる

gearstow set --dpi 400,800,1600 --stage 2 # DPI 3 段、2 段目を使用
gearstow set --polling 1000 --lod 0.7 --debounce 2
gearstow set -p 3 --motion-sync on        # 使用中でないプロファイルも編集できる
gearstow set --button forward=ctrl+shift+f13 --button dpi=volume-up

gearstow layer 1                          # Nape Pro のレイヤー 1 の割り当て
gearstow layer 1 --assign 03=ctrl+c --assign cw=scroll-down --orientation 90

gearstow keyboard                         # キーボードのスイッチ設定
gearstow keyboard --key w,a,s,d           # 指定したキーだけ
gearstow keyboard set --key w,a,s,d --actuation 0.4 --rapid 0.1
gearstow keyboard set --all --rapid-trigger off
gearstow keyboard export keys.json        # 全キーのスイッチ設定を保存
gearstow keyboard import keys.json        # 復元
gearstow keyboard enable-beta             # ベータ対応の機種で、書き込みを有効にする

gearstow profile 2                        # プロファイル切替
gearstow export backup.json               # 全プロファイルを保存
gearstow import backup.json               # 復元
```

すべての項目は `gearstow set --help` で確認できます。
Nape Pro のボタンと動作の名前は `gearstow layer --help`、キーボードの項目は `gearstow keyboard set --help` にあります。長さの単位は mm です。
違うメーカーのマウスを同時につないでいるときは、変更するマウスを `-d 番号` で指定してください。

ボタンの動作に使える名前:

- クリック: `left` `right` `middle` `back` `forward` `disabled`
- DPI: `dpi-loop` `dpi-up` `dpi-down`
- メディア: `play-pause` `next-track` `prev-track` `stop` `mute` `volume-up` `volume-down`
- キー: `ctrl+c` `win+shift+s` `f13` など。矢印キーは `arrowleft` のように書きます

## 安全のための仕組み

- 指定された項目のうち、現在値と違うものだけを書き込みます
- 書き込み後に読み戻して照合します
- メモリ上の値に付いているチェックサムが合わない項目は、配置が違う機種とみなして触りません
- 左クリックがどのボタンにも無くなる設定は拒否します
- 工場出荷時リセットやファームウェア更新のコマンドは実装していません

Logitech では次の点が異なります。

- プロファイル全体を書き直す方式なので、変える項目以外は読み出した内容をそのまま書き戻します
- 書き込みが途中で途切れると、そのプロファイルが工場出荷時の設定に戻る可能性があります。自動でやり直しますが、それでも失敗したときはその旨を表示します

本体メモリをそのまま保存・復元するツールもあります。

```powershell
.\build.ps1 run --example hidpp_memory -- save backup.txt
.\build.ps1 run --example hidpp_memory -- restore backup.txt 1   # プロファイル 1 を戻す
```

## 制限

- マクロの作成・編集はできません (既存のマクロ割り当ては、触らなければそのまま残ります)
- X と Y で別々の DPI は扱えません

## 技術スタック

| 分野 | 使っているもの |
|---|---|
| 言語 | Rust (edition 2024) |
| HID 通信 | [hidapi](https://crates.io/crates/hidapi) 2。Windows では C ライブラリを使わない `windows-native` バックエンド |
| CLI | [clap](https://crates.io/crates/clap) 4 |
| GUI | [egui / eframe](https://crates.io/crates/eframe) 0.38 (OpenGL で描画) |
| 設定ファイルと `--json` 出力 | [serde](https://crates.io/crates/serde) 1、[serde_json](https://crates.io/crates/serde_json) 1 |
| エラー処理 | [thiserror](https://crates.io/crates/thiserror) 2 |
| ビルド | Cargo ワークスペース、PowerShell ([build.ps1](build.ps1)) |

ブラウザエンジンや Electron などの Web 技術は使っていません。

## 構成

| 場所 | 内容 |
|---|---|
| [crates/core](crates/core) | 通信と設定のライブラリ。メーカー非依存の抽象と、Pulsar・Logitech・Keychron Nape Pro・RongYuan (磁気スイッチキーボード) の実装 |
| [crates/cli](crates/cli) | `gearstow` |
| [crates/gui](crates/gui) | `gearstow-gui` (egui) |
| [crates/agent](crates/agent) | `gearstow-tray` と `gearstow-agent` (常駐ツール、試作) |
| [docs/protocol.md](docs/protocol.md) | 解析した Pulsar のプロトコルの仕様 |
| [docs/protocol-logitech.md](docs/protocol-logitech.md) | Logitech (HID++ 2.0) のうち使っている部分 |
| [docs/protocol-nape.md](docs/protocol-nape.md) | Keychron Nape Pro のうち使っている部分 |
| [docs/protocol-rongyuan.md](docs/protocol-rongyuan.md) | 磁気スイッチキーボードのうち使っている部分 |
| [docs/adding-a-driver.md](docs/adding-a-driver.md) | 他社製マウスへの対応方法 |

## ライセンス

[MIT](LICENSE)。依存ライブラリのライセンスは [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) にまとめています。

## 謝辞

プロトコルの理解は次の公開資料に多くを負っています。コードは流用していません。

- [andrewrabert/python-pulsar-mouse-tool](https://github.com/andrewrabert/python-pulsar-mouse-tool)
- [packerlschupfer/pulsar-mouse-linux](https://github.com/packerlschupfer/pulsar-mouse-linux)
- Linux カーネルへの [hid-pulsar パッチ](https://lkml.iu.edu/hypermail/linux/kernel/2603.2/07112.html) (Nikolas Koesling)
- [libratbag](https://github.com/libratbag/libratbag) (Logitech HID++ 2.0)
- [monsgeek-akko-linux](https://github.com/echtzeit-solutions/monsgeek-akko-linux) (RongYuan 製ファームウェアと、機種番号の一覧)
- [Solaar](https://github.com/pwr-Solaar/Solaar) (Logi Bolt レシーバーの登録情報)
- [nvalis/nape_pro](https://github.com/nvalis/nape_pro)、[kir4che/nape-pro-viewer](https://github.com/kir4che/nape-pro-viewer)、[Yucky39/nape-hud](https://github.com/Yucky39/nape-hud)、[Tymon3310/keychron-vial](https://github.com/Tymon3310/keychron-vial) (Keychron Nape Pro)
