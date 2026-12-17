// 保存・元に戻す
import { $ } from "../dom";
import { renderLayers } from "./layers";
import { sanitize } from "./model";
import { renderProps } from "./props";
import { syncSizeUi } from "./size";
import { redraw } from "./stage";
import { ctx, sel, st } from "./state";

/** いまのデザインを置く localStorage のキー */
export const STORE = "designer.v1";
export const SAVE_FAILED = "保存できませんでした（画像が大きすぎるかもしれません）";

export function save() {
  try {
    localStorage.setItem(STORE, JSON.stringify(st.design));
  } catch {
    ctx.toast(SAVE_FAILED, true);
  }
}

/** 履歴をいまのデザインだけにする */
export function resetHistory() {
  st.history = [JSON.stringify(st.design)];
  st.hIndex = 0;
}

/** 変更を確定（元に戻す の 1 歩）。props を作り直すかどうか */
export function commit(rebuildProps = false) {
  const snap = JSON.stringify(st.design);
  if (st.history[st.hIndex] === snap) return;
  st.history = st.history.slice(0, st.hIndex + 1);
  st.history.push(snap);
  if (st.history.length > 100) st.history.shift();
  st.hIndex = st.history.length - 1;
  save();
  updateUndo();
  renderLayers();
  if (rebuildProps) renderProps();
  redraw();
}

/** デザインを丸ごと差し替えたあと、画面をすべて作り直す */
export function refreshAll() {
  syncSizeUi();
  updateUndo();
  renderLayers();
  renderProps();
  redraw();
}

function restore(i: number) {
  const d = sanitize(JSON.parse(st.history[i]!));
  if (!d) return;
  st.hIndex = i;
  st.design = d;
  if (!sel()) st.selected = null;
  save();
  refreshAll();
}
export const undo = () => st.hIndex > 0 && restore(st.hIndex - 1);
export const redo = () => st.hIndex < st.history.length - 1 && restore(st.hIndex + 1);

export function updateUndo() {
  $<HTMLButtonElement>("#d-undo").disabled = st.hIndex <= 0;
  $<HTMLButtonElement>("#d-redo").disabled = st.hIndex >= st.history.length - 1;
}
