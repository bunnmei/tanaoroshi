# docs/ — GitHub Pages サイト

https://bunnmei.github.io/tanaoroshi/ で公開されるアプリのサイトです（日本語 / 英語）。

ローカルで確認

```
python3 -m http.server 8000 -d docs
```

ブラウザで http://localhost:8000/ を開く。

```
docs/
  .nojekyll        Jekyll を通さず、そのまま公開する
  index.html       言語の振り分け（前回選んだ言語 → ブラウザの言語）
  assets/          共通部品（MobileWebCamera・Color Picker の docs と同じもの）
    site.css         デザイン（ライト/ダーク自動切替）
    site.js          ヘッダーの影、言語の記憶、コードのコピーボタン
  img/
    icon.svg         アプリのアイコン（src-tauri/icons/icon.svg のコピー）
    label-example.png ラベルの見本（q30 print-label --preview で作り、枠を付けたもの）
  ja/  en/         各ページの本文
    index.html       トップ
    guide.html       使い方
```

`docs/status.md`・`decisions.md`・`research/` は wb 用のローカル記録で、.gitignore で公開しない。

## 公開のしかた

GitHub のリポジトリ → Settings → Pages → Source を「Deploy from a branch」、Branch を `main` / `/docs` にして保存。
