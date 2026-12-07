// 起動直後のちらつきを防ぐため、前回のテーマを先に当てる（CSP のため inline ではなく別ファイル）
document.documentElement.dataset.theme = localStorage.getItem("theme") || "system";
