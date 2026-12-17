// 自前のタイトルバー：OS の枠（decorations）を消し、ヘッダーで移動・最小化・最大化・閉じるをする。
// OS やデスクトップ環境で見た目が変わらないようにするため。
import { getCurrentWindow } from "@tauri-apps/api/window";
import { $ } from "./dom";

/** ヘッダーのうち、押してもウィンドウを動かさない（操作や文字の選択に使う）もの */
const NO_DRAG = "button, input, select, textarea, a, label, code, [data-no-drag]";

export function initTitlebar() {
  const win = getCurrentWindow();
  const header = $("header");

  header.addEventListener("mousedown", (ev) => {
    if (ev.button !== 0 || (ev.target as Element).closest(NO_DRAG)) return;
    ev.preventDefault();
    // ダブルクリックで最大化／元に戻す（2 回目の mousedown で判定。dblclick はドラッグ中に来ないことがある）
    if (ev.detail === 2) void win.toggleMaximize();
    else void win.startDragging();
  });

  $("#win-min").onclick = () => void win.minimize();
  $("#win-max").onclick = () => void win.toggleMaximize();
  // 閉じる要求は Rust 側（同期してから閉じる）が受け取る
  $("#win-close").onclick = () => void win.close();

  const showMax = async () => {
    const max = await win.isMaximized();
    document.documentElement.classList.toggle("maximized", max);
    $("#win-max").title = max ? "元に戻す" : "最大化";
  };
  void win.onResized(() => void showMax());
  void showMax();
}
