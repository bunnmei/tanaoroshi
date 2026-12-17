// ラベル作成画面：文字・QR・画像（SVG/PNG）・枠や線を置いて、Q30 で印刷する
// ここは起動と全体のつなぎ。中身はモジュールごと：
//   state（共有の状態）・history（保存・元に戻す）・stage（描画）・pointer（マウス）・edit（追加・削除など）
//   layers（重なりの一覧）・props / widgets（プロパティ欄）・size（長さ）・templates・keys（キー・貼り付け・ドロップ）
import { api } from "../api";
import { $ } from "../dom";
import { packBits } from "./bitmap";
import { add, addImageFile, pickFile } from "./edit";
import { commit, redo, refreshAll, resetHistory, save, STORE, undo } from "./history";
import { initKeys } from "./keys";
import { emptyDesign, labelWidth, newElement, sanitize, type Design } from "./model";
import { initPointer } from "./pointer";
import { setOnAssetReady } from "./render";
import { SAMPLES } from "./samples";
import { initSize } from "./size";
import { draw, redraw } from "./stage";
import { ctx, setCtx, st, type Ctx } from "./state";
import { initTemplates } from "./templates";

export type { Ctx };

async function print() {
  if (!st.out) draw();
  const r = st.out!;
  if (!r.bits.some((v) => v)) {
    ctx.toast("何も描かれていません", true);
    return;
  }
  const copies = Math.max(1, Math.min(99, parseInt($<HTMLInputElement>("#d-copies").value, 10) || 1));
  const btn = $<HTMLButtonElement>("#d-print");
  btn.disabled = true;
  try {
    const n = await ctx.print(`印刷中… ${copies} 枚`, () => api.printBitmap(r.w, r.h, packBits(r.bits, r.w, r.h), copies));
    if (n !== undefined) ctx.toast(`${copies} 枚印刷しました`);
  } finally {
    btn.disabled = false;
  }
}

/** 以前の版の、まだ何も触っていない最初のデザイン（「テキスト」だけ） */
function isUntouchedDefault(d: Design): boolean {
  const e = d.elements[0];
  return d.elements.length === 1 && e?.kind === "text" && e.text === "テキスト";
}

/** 保存してあるデザインを読む。初めてなら（または触っていない古い既定なら）見本を開く */
function restoreDesign() {
  let restored: Design | null = null;
  try {
    restored = sanitize(JSON.parse(localStorage.getItem(STORE) ?? "null"));
  } catch {
    restored = null;
  }
  const first = !restored || isUntouchedDefault(restored);
  if (!restored) {
    restored = emptyDesign(ctx.defaultLenMm());
    restored.elements.push(newElement("text", labelWidth(restored)));
  }
  st.design = restored;
  resetHistory();
  // 初めて開いたときは見本から始める（何ができるか一目でわかるように）
  if (first) {
    void SAMPLES[0]!.make().then((d) => {
      st.design = d;
      resetHistory();
      st.selected = null;
      save();
      refreshAll();
    });
  }
}

export function initDesigner(c: Ctx) {
  setCtx(c);
  restoreDesign();
  setOnAssetReady(redraw);

  // 追加
  $("#d-add-text").onclick = () => add(newElement("text", labelWidth(st.design)));
  $("#d-add-qr").onclick = () => add(newElement("qr", labelWidth(st.design)));
  $("#d-add-image").onclick = () => pickFile((f) => void addImageFile(f));
  $("#d-add-rect").onclick = () => add(newElement("rect", labelWidth(st.design)));
  $("#d-add-line").onclick = () => add(newElement("line", labelWidth(st.design)));

  // サイズ・表示
  initSize();
  const zoomSel = $<HTMLSelectElement>("#d-zoom");
  zoomSel.onchange = () => {
    st.zoomSetting = zoomSel.value === "fit" ? "fit" : parseInt(zoomSel.value, 10);
    redraw();
  };
  $<HTMLInputElement>("#d-margin").onchange = (ev) => {
    st.showMargin = (ev.target as HTMLInputElement).checked;
    redraw();
  };
  $("#d-undo").onclick = undo;
  $("#d-redo").onclick = redo;
  $("#d-clear").onclick = () => {
    if (!st.design.elements.length) return;
    st.design.elements = [];
    st.selected = null;
    commit(true);
    ctx.toast("すべて消しました（Ctrl+Z で戻せます）");
  };

  initTemplates();
  $("#d-print").onclick = () => void print();
  initPointer();
  initKeys();
  new ResizeObserver(() => st.active && st.zoomSetting === "fit" && redraw()).observe($("#d-stage-wrap"));

  refreshAll();
}

/** 設定（印刷位置の調整など）が変わったとき */
export function designerSettingsChanged() {
  if (st.active) redraw();
}

/** 画面を切り替えたとき */
export function showDesigner(on: boolean) {
  st.active = on;
  if (on) redraw();
}
