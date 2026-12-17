# parts_management — AI向けガイド

## この製品
Tanaoroshi：電子パーツの在庫管理デスクトップアプリ（Tauri＋Rust。Linux・Windows・macOS）。Phomemo Q30 に BLE で QR ラベル（パーツ・保管場所・自由なラベル）を印刷し、スマホは LAN のページ（/p/<id>・/L/<場所>）か Android アプリ（android/、Compose）で在庫を ± する。DB は git リポジトリ（JSON）と同期できる（core/sync）。
Tauri のコマンドは src-tauri/src/ の機能別モジュール、画面は ui/src/（ラベル作成は ui/src/designer/）。
Android のビルドは JAVA_HOME=/opt/android-studio/jbr。
Q30 のプロトコルと BlueZ の注意点は README.md と docs/research/q30-protocol.md。BLE は Linux が bluer、Windows・macOS が btleplug（core/printer/src/ble/、`--features phomemo/btleplug` で Linux でも btleplug を試せる）。OS ごとのインストーラーは src-tauri/tauri.{linux,windows,macos}.conf.json。

## 構成
構成の正は hub.toml（この節は `wb agents sync` が生成。手で書き換えない）。
- アプリ desktop: ./
- アプリ android: android/
- 状態: docs/status.md  決定: docs/decisions.md
- 実行できるタスク（wb run <名前>）:
  - android-install: `./gradlew installDebug`（android） 注意: USB でつないだスマホにデバッグ版を入れる
  - android-test: `./gradlew testDebugUnitTest`（android）
  - build: `npm run tauri build`（.） 注意: deb・rpm を作る
  - dev: `npm run tauri dev`（.） 注意: スマホ用サーバも 0.0.0.0:8080 で起動する
  - q30: `cargo run -q -p q30 -- {cmd}`（.） 実行時に聞く: cmd 注意: 例: --arg cmd=scan / info / status / print-test
  - test: `cargo test --workspace`（.）
  - test-ui: `npm test`（.） 注意: vitest
  - typecheck: `npm run typecheck`（.）

## ルール
- 応答は日本語。コード・コマンドは英語のまま。
- 決定事項は docs/decisions.md に1行追記してよい（確認不要）。
- 区切りで docs/status.md の「現在の状態」「次にやること」を更新してよい（確認不要）。
- fab/ と build/ は生成物。直接編集しない。
- ユーザーが貼る画像は inbox/ にある。
- ファイルは削除しない。不要なら _archive/ へ移動を提案する。

## wb コマンド（全一覧: wb help --json / docs/wb-cli.md）
- wb status --json    状態の要約
- wb path [<名前>]    場所を調べる（名前なしで一覧）
- wb open <名前>      KiCad などで開く
- wb run <task>       hub.toml の tasks を実行
- wb decide "..." --why "..."   決定ログに追記
- wb note "..."       inbox/notes.md にメモ
- wb ignore why <path> 無視されている理由
- wb run android-install
- wb run android-test
- wb run build
- wb run dev
- wb run q30
- wb run test
- wb run test-ui
- wb run typecheck
