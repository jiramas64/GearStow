# 変更履歴

## 未公開

- 常駐ツール `gearstow-tray` (通知領域版) と `gearstow-agent` (コマンド版) を追加 (試作。Windows と Logi Bolt 接続の Signature M650 のみ)。動いている間だけ、中・戻る・進むボタンの割り当てを変える。通知領域版は、サインイン時の自動起動を選べる。Windows のインストーラで選んだときだけ入る

## 0.3.0

- 名前を RustPulsar から GearStow に変更。コマンドは `rpulsar` から `gearstow` に、画面版は `rpulsar-gui` から `gearstow-gui` に変わる
- Windows のインストーラ、deb、Arch 用パッケージは、入っている RustPulsar を置き換える。ZIP と AppImage は、古いファイルを手で削除する
- ベータ対応のキーボードで書き込みを有効にしてあれば、そのまま引き継ぐ

## 0.2.1

- Keychron Nape Pro のファームウェア 1.3.3 に対応

## 0.2.0

- Logi Bolt レシーバーに登録されたマウスをすべて一覧に出す。2 番目以降に登録したマウスが「スリープ中」と表示される問題を修正
- Logitech Signature M650 の電池残量と DPI の表示
- Keychron Nape Pro (USB 接続) の DPI、ポーリングレート、レイヤーごとの割り当てと向きの変更

## 0.1.0

最初の公開版。

- Pulsar の Nordic 系マウスの設定と電池残量の表示 (X3 CrazyLight は実機で確認済み、ほかはベータ)
- Logitech G PRO X SUPERLIGHT の DPI とポーリングレートの変更
- 磁気スイッチキーボードの作動点やラピッドトリガーの変更 (Attack Shark R85 HE と MonsGeek FUN60 MAX は実機で確認済み、ほかはベータ)
- Windows、Debian 系、Arch 系のパッケージと AppImage。Linux では実際の機器での確認はまだ
