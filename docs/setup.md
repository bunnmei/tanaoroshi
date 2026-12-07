# 環境構築

## 必要なもの
- Rust（stable）、dbus-devel（bluer が BlueZ を D-Bus で使う）
- BlueZ が動いていること（`systemctl is-active bluetooth`）

## 手順
1. Q30 の電源を入れ、スマホ側の接続を切る（BLE は同時に 1 台まで）
2. `cargo run -p q30 -- scan`
