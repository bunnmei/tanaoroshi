# Tanaoroshi

家にある電子パーツの在庫管理（Tauri v2 + Rust + TypeScript。Linux・Windows・macOS）。
パーツごとに Phomemo Q30 で QR ラベルを印刷して袋に貼り、スマホの標準カメラで読むと、パーツのページが開いて在庫を ± できます（PC アプリが LAN にスマホ用のページを出す）。

使い方: https://bunnmei.github.io/tanaoroshi/

- Q30 に Bluetooth LE で直接印刷（12×30 / 12×40 mm、QR ＋文字 4 行、まとめ印刷）
- 保管場所は自分で作る一覧からプルダウンで選ぶ（追加・名前変更・並べ替え）。場所のラベルも印刷でき、QR を読むとそこのパーツ一覧が出る
- ラベル作成画面：文字・QR・画像（SVG / PNG）・枠や線を自由に置いて印刷（見たままの 1bit プレビュー、テンプレート保存）
- 印刷位置の調整（確認用ラベルで ±4 mm）。ずらして印刷できなくなった端は避けて描く
- スマホにアプリ不要。QR の URL を開くと `−1` `+1`「使う」「補充」で在庫を変更、PC の画面にすぐ反映
- 分類は回路図の記号（R C L D Q U J SW Y F K M）＋ H 機構部品 / W 電線 / X 消耗品 / FIL フィラメント
- 増減の記録、最低数量を下回ると赤表示、アーカイブ（消さずに隠す）、ライト / ダーク
- Android アプリ（任意）：アプリ内のカメラでラベルを続けて読み、検索・在庫 ±（登録は PC）。パーツの QR からは ID、場所の QR からは名前だけ使うので PC の IP が変わっても使える
- 別の PC と同期：在庫を自分の git リポジトリ（GitHub の非公開リポジトリなど）に JSON で置き、起動時・終了時・ボタンで同期

## 構成

```
core/printer/   Q30（D30 系）のプロトコルと BLE（Linux: bluer / BlueZ、Windows・macOS: btleplug）
core/label/     ラベル画像（QR ＋文字）を 1bit で作る
core/inventory/ 在庫 DB（SQLite）
core/web/       スマホ用のページ（/p/<ID>・/L/<場所>）と API（axum、0.0.0.0:8080）
core/sync/      git リポジトリとの同期（parts.json / stock_log.json / locations.json）
src-tauri/      デスクトップアプリ（上をまとめる）
  src/           lib.rs（起動・コマンドの登録）、settings / parts / labels / printer / server / syncing.rs
ui/             画面（フレームワークなしの TypeScript）
  src/           main.ts 在庫画面、locations.ts 保管場所の一覧、preview.ts ラベルのプレビュー、dom.ts 共通の部品
  src/designer/  ラベル作成画面（描画は Canvas → 1bit、print_bitmap コマンドで印刷）
tools/q30/      Q30 のデバッグ CLI
android/        Android アプリ（Kotlin / Compose / CameraX / ML Kit）
docs/           GitHub Pages
```

## 開発

前提: Node.js 20.19+ / 22.12+、Rust、[Tauri の前提パッケージ](https://v2.tauri.app/start/prerequisites/)（`webkit2gtk4.1-devel` など）、`dbus-devel`、日本語フォント（Fedora: `google-noto-sans-cjk-fonts` / Debian・Ubuntu: `fonts-noto-cjk`。Windows・macOS は OS の游ゴシック・ヒラギノを使い、Noto Sans CJK が入っていればそちらを優先）。Windows・macOS では `dbus-devel` などは不要、Mac は Xcode の Command Line Tools

```sh
npm install
npm run tauri dev     # 開発（スマホ用サーバも 0.0.0.0:8080 で起動）
npm run tauri build   # deb / rpm を作る
cargo test --workspace
npm test              # UI の小さな関数（vitest）
```

### Android

JDK 25（Android Studio 同梱の JBR でよい）と Android SDK 37。

```sh
cd android
./gradlew testDebugUnitTest   # 単体テスト
./gradlew installDebug        # USB でつないだスマホに入れる（ID は .debug 付き）
```

使う API は PC の `/api/info`・`/api/parts?q=`・`/api/parts/{id}`・`POST /api/parts/{id}/adjust`・`POST /api/parts/{id}/show`（PC の画面に詳細を出す）・`GET /api/locations`・`POST /api/parts/{id}/location`（場所を変える）。Android 17（targetSdk 37）では LAN の PC につなぐのに `ACCESS_LOCAL_NETWORK` の実行時の許可が要る（無いと接続がタイムアウトする）。

**USB と Wi-Fi**：PC のアプリは数秒ごとに `adb devices` を見て、つながったスマホに `adb reverse tcp:<port> tcp:<port>` をかける（ヘッダーに「USB: 機種名」）。アプリは `127.0.0.1:<port>`（USB）を先に試し、つながらなければ設定した Wi-Fi のアドレスへ。在庫の ± だけは、つないだ後の失敗では送り直さない（二重になるため）。adb は PATH・`$ANDROID_HOME`・`~/Android/Sdk` から探す。

### 日本語入力（Wayland）

Wayland で `GTK_IM_MODULE=fcitx`（または ibus）だと、WebKitGTK で変換中の文字が見えず「＿」も打てない。アプリは起動時に `GTK_IM_MODULE=wayland` に切り替える（`src-tauri/src/main.rs`。`TANAOROSHI_KEEP_IM=1` で切り替えない）。

### 同期のしくみ

`core/sync` は PC に入っている `git` コマンドを使います（認証も PC の設定まかせ。パスワードの入力待ちにはしない）。

- 手元の作業用クローンは `~/.local/share/io.github.bunnmei.tanaoroshi/sync/` に、URL ごとに作る
- 片方だけ変わっていれば送る／受け取る。受け取る前に DB を `backups/parts-日時.db` に残す
- 両方で変わっていれば画面で選ぶ。「この PC を残す」は相手の最新の上に新しいコミットを重ねる（force push しない）

### Q30 のデバッグ CLI

アプリを使わずにプリンタを直接操作できます。プロトコルを調べたときに使ったものです。

```sh
cargo run -p q30 -- scan                    # 近くの BLE 機器（Phomemo に ★）
cargo run -p q30 -- info                    # FW・電池・シリアル・用紙など
cargo run -p q30 -- listen --poll           # 用紙の有無の変化を見る
cargo run -p q30 -- print-test arrow        # 向き・寸法の確認用の柄
cargo run -p q30 -- print-label --label 12x30 --id 1 --line 抵抗 --line 10k --preview out.png
cargo run -p q30 -- print-label --label 12x40 --big --qr "HTTP://192.168.0.10:8080/L/A-1" --line A-1 --offset-x=-16  # 場所ラベル（位置の調整つき）
cargo run -p q30 -- -v raw "1f 11 08"       # 生のコマンドを送る（-v で送受信を表示）
```

わかっている Q30 の動作:

- GATT はサービス `0xFF00`、書き込み `0xFF02`、通知 `0xFF03`。LE の広告は `0xAF30`
- Classic（SPP）でも見えるため、BlueZ が BR/EDR で接続しに行き「No more profiles to connect to」になることがある → スキャンを LE だけにし、失敗したら BlueZ のキャッシュを消して LE でつなぎ直す（`core/printer/src/ble/bluez.rs`）
- 印刷は `1B 40 1D 76 30 00 wL wH hL hH` ＋ 1bit ラスタ（幅 96 ドット、90° 時計回りに回す）＋ `1B 64 00`
- 問い合わせ `1F 11 xx` → 通知 `1A <type> <value>`。用紙の有無は変わると自分から通知してくる。カバーのセンサーはない
- 濃度のコマンドは効かない。薄いときは給電を見直す（PC の USB では電流が足りない）
- 頭出しの位置は個体で少しずれる。設定の `offset_x/offset_y`（ドット）で絵をずらし、ずらして切れる端には描かない（`label::Spec::with_offset`）

## リリースの手順

`v1.2.3` のようなタグを push すると、GitHub Actions（`.github/workflows/release.yml`）が Windows（NSIS の setup.exe）・macOS（Apple Silicon の dmg）・Linux（deb / rpm）と Android（APK）をビルドし、GitHub Release の**下書き**に添付します。main への push と PR では `.github/workflows/ci.yml` が Linux・Windows・macOS でテストを回します。署名はしていないので、初回の起動で OS の警告が出ます（Release の説明に回避方法あり）。

Android の APK は、リポジトリの Secrets に署名鍵（`ANDROID_KEYSTORE_BASE64`・`ANDROID_KEYSTORE_PASSWORD`・`ANDROID_KEY_ALIAS`・`ANDROID_KEY_PASSWORD`）を登録したときだけ作ります（署名が毎回変わると上書きインストールできないため）。

### 1. バージョンを上げる

```sh
python3 scripts/bump_version.py v1.2.3
```

| ファイル | 書き換える場所 | 備考 |
| --- | --- | --- |
| `src-tauri/tauri.conf.json` | `"version"` | **タグと一致しないと Actions がエラーで止まる** |
| `src-tauri/Cargo.toml` | `[package]` の `version` | |
| `Cargo.lock` | `tanaoroshi` の `version` | workspace のルートにある |
| `package.json` | `"version"` | |
| `package-lock.json` | 先頭と `packages[""]` の `"version"` | |
| `android/app/build.gradle.kts` | `versionName` の既定値・`versionCode` | `versionCode` は 1 増やす。CI ではタグ名が versionName になる |

### 2. コミットしてタグを付ける

```sh
git add -A
git commit -m "v1.2.3"
git push origin main
git tag v1.2.3
git push origin v1.2.3
```

### 3. 公開する

Actions が終わったら、GitHub の Releases に下書きができています。内容を確かめて「Publish release」を押します。

## ライセンス

[0BSD](LICENSE)
