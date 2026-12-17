// ラベルの上のマウス操作：選ぶ・ドラッグで移動・四隅で大きさ変更
import { $ } from "../dom";
import { snapCenter } from "./bitmap";
import { select } from "./edit";
import { commit } from "./history";
import { clone, HEAD_DOTS, labelWidth, type El } from "./model";
import { updateGeometryInputs } from "./props";
import { corners, redraw, type Corner } from "./stage";
import { sel, st, stage } from "./state";

interface Drag {
  mode: "move" | Corner;
  id: string;
  sx: number;
  sy: number;
  orig: El;
  moved: boolean;
}
let drag: Drag | null = null;

/** ステージの左上からの位置（画面の px） */
function localPx(ev: PointerEvent): [number, number] {
  const r = stage().getBoundingClientRect();
  return [ev.clientX - r.left, ev.clientY - r.top];
}

/** 要素の四隅のうち、(px, py) の近くにあるもの */
function cornerAt(e: El, px: number, py: number): Corner | undefined {
  return corners(e).find(([hx, hy]) => Math.abs(px - hx) <= 8 && Math.abs(py - hy) <= 8)?.[2];
}

/** (x, y)（ドット）が要素の枠の中か */
const contains = (e: El, x: number, y: number) => x >= e.x && x <= e.x + e.w && y >= e.y && y <= e.y + e.h;

function onDown(ev: PointerEvent) {
  if (ev.button !== 0) return;
  const [px, py] = localPx(ev);
  const [x, y] = [px / st.zoom, py / st.zoom];
  const cur = sel();
  // 角（選んでいる要素）
  const corner = cur && cornerAt(cur, px, py);
  if (cur && corner) {
    drag = { mode: corner, id: cur.id, sx: x, sy: y, orig: clone(cur), moved: false };
    stage().setPointerCapture(ev.pointerId);
    return;
  }
  // 上にあるものから
  const hit = [...st.design.elements].reverse().find((e) => contains(e, x, y));
  select(hit?.id ?? null);
  if (hit) {
    drag = { mode: "move", id: hit.id, sx: x, sy: y, orig: clone(hit), moved: false };
    stage().setPointerCapture(ev.pointerId);
  }
}

function onMove(ev: PointerEvent) {
  const c = stage();
  const [px, py] = localPx(ev);
  const zoom = st.zoom;
  if (!drag) {
    // カーソルの形
    const cur = sel();
    const corner = cur && cornerAt(cur, px, py);
    if (corner) c.style.cursor = corner === "nw" || corner === "se" ? "nwse-resize" : "nesw-resize";
    else {
      const [x, y] = [px / zoom, py / zoom];
      c.style.cursor = st.design.elements.some((e) => contains(e, x, y)) ? "move" : "default";
    }
    return;
  }
  const e = st.design.elements.find((v) => v.id === drag!.id);
  if (!e) return;
  const [x, y] = [px / zoom, py / zoom];
  const dx = Math.round(x - drag.sx);
  const dy = Math.round(y - drag.sy);
  if (dx || dy) drag.moved = true;
  const o = drag.orig;
  const W = labelWidth(st.design);
  const tol = Math.max(1, Math.round(6 / zoom));
  if (drag.mode === "move") {
    const sx = snapCenter(o.x + dx, e.w, W, ev.altKey ? -1 : tol);
    const sy = snapCenter(o.y + dy, e.h, HEAD_DOTS, ev.altKey ? -1 : tol);
    e.x = sx.pos;
    e.y = sy.pos;
    st.guides = { x: sx.snapped, y: sy.snapped };
  } else {
    let x0 = o.x;
    let y0 = o.y;
    let x1 = o.x + o.w;
    let y1 = o.y + o.h;
    if (drag.mode.includes("w")) x0 = Math.min(x1 - 4, o.x + dx);
    if (drag.mode.includes("e")) x1 = Math.max(x0 + 4, o.x + o.w + dx);
    if (drag.mode.includes("n")) y0 = Math.min(y1 - 4, o.y + dy);
    if (drag.mode.includes("s")) y1 = Math.max(y0 + 4, o.y + o.h + dy);
    let w = x1 - x0;
    let h = y1 - y0;
    // 比率を保つ（画像の「比率を保つ」・QR・Shift）
    const ratio =
      e.kind === "image" && e.keepAspect ? e.aspect : e.kind === "qr" ? 1 : ev.shiftKey ? o.w / o.h : 0;
    if (ratio > 0) {
      if (Math.abs(dx) >= Math.abs(dy) * ratio) h = Math.max(4, Math.round(w / ratio));
      else w = Math.max(4, Math.round(h * ratio));
      if (drag.mode.includes("w")) x0 = x1 - w;
      if (drag.mode.includes("n")) y0 = y1 - h;
    }
    Object.assign(e, { x: x0, y: y0, w, h });
  }
  updateGeometryInputs();
  redraw();
}

function onUp() {
  if (!drag) return;
  const moved = drag.moved;
  drag = null;
  st.guides = { x: false, y: false };
  if (moved) commit();
  else redraw();
}

export function initPointer() {
  const s = stage();
  s.addEventListener("pointerdown", onDown);
  s.addEventListener("pointermove", onMove);
  s.addEventListener("pointerup", onUp);
  s.addEventListener("pointercancel", onUp);
  s.addEventListener("dblclick", () => {
    if (sel()?.kind === "text") document.getElementById("d-text")?.focus();
  });
  $("#d-stage-wrap").addEventListener("pointerdown", (ev) => {
    if (ev.target === ev.currentTarget) select(null);
  });
}
