# 環境構築

## 必要なもの
- Rust（stable）、Node.js 20.19+ / 22.12+、Tauri の前提パッケージ（`webkit2gtk4.1-devel` など）、`dbus-devel`（bluer が BlueZ を D-Bus で使う）
- 日本語フォント（Fedora: `google-noto-sans-cjk-fonts`）。ラベルの文字に Noto Sans CJK JP Bold を使う
- BlueZ が動いていること（`systemctl is-active bluetooth`）
- Android を触るとき：`JAVA_HOME=/opt/android-studio/jbr`、Android SDK 37

## 手順
1. `npm install`
2. Q30 の電源を入れ、スマホの公式アプリの接続を切る（BLE は同時に 1 台まで）
3. `wb run q30 --arg cmd=scan` で Q30 が見えるか確かめる
4. `wb run dev` で起動（スマホ用サーバも 0.0.0.0:8080）。タイトルバーのアイコンを出すには一度 `scripts/dev_desktop_entry.sh`
