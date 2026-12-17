// 要素の選択・追加・画像・重なり・複製・削除
import { el } from "../dom";
import { commit } from "./history";
import { renderLayers } from "./layers";
import { clone, labelWidth, newId, newImage, type El, type ImageEl } from "./model";
import { renderProps } from "./props";
import { imageAspect } from "./render";
import { redraw } from "./stage";
import { ctx, sel, st } from "./state";

export function select(id: string | null) {
  if (st.selected === id) return;
  st.selected = id;
  renderLayers();
  renderProps();
  redraw();
}

let typingTimer = 0;
/** 入力中は描き直しだけ、少し止まったら確定 */
export function changed(rebuildProps = false) {
  redraw();
  clearTimeout(typingTimer);
  typingTimer = window.setTimeout(() => commit(rebuildProps), 500);
}

export function add(e: El) {
  st.design.elements.push(e);
  st.selected = e.id;
  commit(true);
}

function readDataUrl(f: File): Promise<string> {
  return new Promise<string>((res, rej) => {
    const r = new FileReader();
    r.onload = () => res(String(r.result));
    r.onerror = () => rej(r.error);
    r.readAsDataURL(f);
  });
}

export async function addImageFile(f: File) {
  if (!f.type.startsWith("image/")) {
    ctx.toast(`画像ではありません: ${f.name}`, true);
    return;
  }
  if (f.size > 4 * 1024 * 1024) {
    ctx.toast("4 MB までの画像にしてください", true);
    return;
  }
  const src = await readDataUrl(f);
  const svgText = f.type === "image/svg+xml" ? await f.text() : undefined;
  const aspect = await imageAspect(src, svgText);
  add(newImage(src, f.name, aspect, labelWidth(st.design)));
}

export async function replaceImage(e: ImageEl, f: File) {
  const src = await readDataUrl(f);
  const svgText = f.type === "image/svg+xml" ? await f.text() : undefined;
  e.src = src;
  e.name = f.name;
  e.aspect = await imageAspect(src, svgText);
  if (e.keepAspect) e.w = Math.max(4, Math.round(e.h * e.aspect));
  commit(true);
}

export function pickFile(onPick: (f: File) => void) {
  const input = el("input", { type: "file", accept: "image/svg+xml,image/png,image/jpeg,image/webp,image/gif" });
  input.onchange = () => {
    const f = input.files?.[0];
    if (f) onPick(f);
  };
  input.click();
}

export function moveLayer(id: string, dir: 1 | -1) {
  const arr = st.design.elements;
  const i = arr.findIndex((e) => e.id === id);
  const j = i + dir;
  if (i < 0 || j < 0 || j >= arr.length) return;
  [arr[i], arr[j]] = [arr[j]!, arr[i]!];
  commit();
}

export function duplicate() {
  const e = sel();
  if (!e) return;
  add({ ...clone(e), id: newId(), x: e.x + 8, y: e.y + 8 });
}

export function remove() {
  const e = sel();
  if (!e) return;
  st.design.elements = st.design.elements.filter((v) => v.id !== e.id);
  st.selected = null;
  commit(true);
}
