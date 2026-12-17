// ラベル作成画面：文字・QR・画像（SVG/PNG）・枠や線を置いて、Q30 で印刷する
import { api } from "../api";
import { $, el, onTextInput } from "../dom";
import { dotsToMm, mmToDots, packBits, snapCenter } from "./bitmap";
import {
  clone,
  elementTitle,
  emptyDesign,
  FONTS,
  HEAD_DOTS,
  labelWidth,
  newElement,
  newId,
  newImage,
  sanitize,
  type Design,
  type El,
  type ImageEl,
} from "./model";
import { imageAspect, render, setOnAssetReady, type Rendered } from "./render";
import { SAMPLES } from "./samples";

/** main.ts から渡してもらう共通の部品 */
export interface Ctx {
  toast(msg: string, isError?: boolean): void;
  run<T>(f: () => Promise<T>): Promise<T | undefined>;
  /** 印刷中の表示をして f を実行する（二重に印刷しない）。ほかの印刷中なら何もせず undefined */
  print<T>(text: string, f: () => Promise<T>): Promise<T | undefined>;
  defaultLenMm(): number;
  /** 印刷位置の調整（横、ドット。- で左へ）。ずらした分の端は印刷されない */
  offsetX(): number;
}

const STORE = "designer.v1";
const TEMPLATES = "designer.templates.v1";
const SIZES = [30, 40, 50];

let ctx: Ctx;
let design: Design = emptyDesign(30);
let selected: string | null = null;
let out: Rendered | null = null;
let zoomSetting: "fit" | number = "fit";
let zoom = 6;
let showMargin = true;
let guides = { x: false, y: false };
let history: string[] = [];
let hIndex = -1;
let active = false;

const stage = () => $<HTMLCanvasElement>("#d-stage");

/** 印刷されない端の幅（ドット）。印刷位置の調整でずらした分 */
function unprintable(): { start: number; end: number } {
  const off = ctx?.offsetX() ?? 0;
  return { start: Math.max(0, -off), end: Math.max(0, off) };
}

/** 印刷されない端に、要素の黒い部分がかかっていれば警告を足す */
function warnUnprintable(r: Rendered) {
  const { start, end } = unprintable();
  if (!start && !end) return;
  const zones: [number, number, string][] = [];
  if (start) zones.push([0, start, `左端 ${dotsToMm(start)} mm`]);
  if (end) zones.push([r.w - end, r.w, `右端 ${dotsToMm(end)} mm`]);
  for (const e of design.elements) {
    if (r.warnings.has(e.id)) continue;
    for (const [z0, z1, name] of zones) {
      const x0 = Math.max(z0, Math.floor(e.x));
      const x1 = Math.min(z1, Math.ceil(e.x + e.w));
      const y0 = Math.max(0, Math.floor(e.y));
      const y1 = Math.min(r.h, Math.ceil(e.y + e.h));
      let ink = false;
      for (let y = y0; y < y1 && !ink; y++) for (let x = x0; x < x1 && !ink; x++) ink = r.bits[y * r.w + x] === 1;
      if (ink) {
        r.warnings.set(e.id, `${name}にかかっています。ここは印刷されません（設定の「印刷位置の調整」でずらした分）`);
        break;
      }
    }
  }
}
const sel = (): El | undefined => design.elements.find((e) => e.id === selected);

// ---------- 保存・元に戻す ----------

function save() {
  try {
    localStorage.setItem(STORE, JSON.stringify(design));
  } catch {
    ctx.toast("保存できませんでした（画像が大きすぎるかもしれません）", true);
  }
}

/** 変更を確定（元に戻す の 1 歩）。props を作り直すかどうか */
function commit(rebuildProps = false) {
  const snap = JSON.stringify(design);
  if (history[hIndex] === snap) return;
  history = history.slice(0, hIndex + 1);
  history.push(snap);
  if (history.length > 100) history.shift();
  hIndex = history.length - 1;
  save();
  updateUndo();
  renderLayers();
  if (rebuildProps) renderProps();
  redraw();
}

function restore(i: number) {
  const d = sanitize(JSON.parse(history[i]!));
  if (!d) return;
  hIndex = i;
  design = d;
  if (!sel()) selected = null;
  save();
  syncSizeUi();
  updateUndo();
  renderLayers();
  renderProps();
  redraw();
}
const undo = () => hIndex > 0 && restore(hIndex - 1);
const redo = () => hIndex < history.length - 1 && restore(hIndex + 1);

function updateUndo() {
  $<HTMLButtonElement>("#d-undo").disabled = hIndex <= 0;
  $<HTMLButtonElement>("#d-redo").disabled = hIndex >= history.length - 1;
}

// ---------- 描画 ----------

let raf = 0;
function redraw() {
  if (raf) return;
  raf = requestAnimationFrame(() => {
    raf = 0;
    draw();
  });
}

const small = document.createElement("canvas");

function draw() {
  out = render(design);
  warnUnprintable(out);
  const { w: W, h: H, bits } = out;
  // 1 ドット = 1 画素の画像
  small.width = W;
  small.height = H;
  const sctx = small.getContext("2d")!;
  const img = sctx.createImageData(W, H);
  for (let i = 0; i < W * H; i++) {
    const v = bits[i] ? 24 : 255;
    img.data[i * 4] = v;
    img.data[i * 4 + 1] = v;
    img.data[i * 4 + 2] = v;
    img.data[i * 4 + 3] = 255;
  }
  sctx.putImageData(img, 0, 0);

  // 倍率
  const wrap = $("#d-stage-wrap");
  if (zoomSetting === "fit") {
    // 幅と高さの両方に収まる整数倍（狭い画面では 1 倍まで下げる）
    const cs = getComputedStyle(wrap);
    const padX = parseFloat(cs.paddingLeft) + parseFloat(cs.paddingRight) + 8;
    const padY = parseFloat(cs.paddingTop) + parseFloat(cs.paddingBottom) + 8;
    const aw = Math.max(W, wrap.clientWidth - padX);
    const ah = Math.max(H, wrap.clientHeight - padY);
    zoom = Math.max(1, Math.min(10, Math.floor(Math.min(aw / W, ah / H))));
  } else zoom = zoomSetting;
  const c = stage();
  const dpr = window.devicePixelRatio || 1;
  c.width = Math.round(W * zoom * dpr);
  c.height = Math.round(H * zoom * dpr);
  c.style.width = `${W * zoom}px`;
  c.style.height = `${H * zoom}px`;
  const g = c.getContext("2d")!;
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  g.imageSmoothingEnabled = false;
  g.drawImage(small, 0, 0, W * zoom, H * zoom);

  // 印刷されない端（印刷位置の調整でずらした分）
  const skip = unprintable();
  if (skip.start || skip.end) {
    g.save();
    g.fillStyle = "rgba(217,48,37,0.18)";
    g.strokeStyle = "rgba(217,48,37,0.6)";
    const zone = (x: number, w: number) => {
      g.fillRect(x * zoom, 0, w * zoom, H * zoom);
      line(g, (x === 0 ? w : x) * zoom + 0.5, 0, (x === 0 ? w : x) * zoom + 0.5, H * zoom);
    };
    if (skip.start) zone(0, skip.start);
    if (skip.end) zone(W - skip.end, skip.end);
    g.restore();
  }
  // 余白の目安（印刷できる範囲の端から 1 mm は欠けやすい）
  if (showMargin) {
    const x0 = skip.start + 8;
    g.save();
    g.strokeStyle = "rgba(43,95,217,0.35)";
    g.setLineDash([4, 4]);
    g.strokeRect(x0 * zoom + 0.5, 8 * zoom + 0.5, (W - skip.end - 8 - x0) * zoom - 1, (H - 16) * zoom - 1);
    g.restore();
  }
  // 中心のガイド
  g.save();
  g.strokeStyle = "#e0337a";
  g.lineWidth = 1;
  if (guides.x) line(g, (W / 2) * zoom, 0, (W / 2) * zoom, H * zoom);
  if (guides.y) line(g, 0, (H / 2) * zoom, W * zoom, (H / 2) * zoom);
  g.restore();
  // 要素の枠
  for (const e of design.elements) {
    const isSel = e.id === selected;
    const warn = out.warnings.has(e.id);
    g.save();
    g.strokeStyle = warn ? "#d93025" : isSel ? "#2b5fd9" : "rgba(43,95,217,0.28)";
    g.lineWidth = isSel ? 2 : 1;
    if (!isSel) g.setLineDash([3, 3]);
    g.strokeRect(e.x * zoom + 0.5, e.y * zoom + 0.5, e.w * zoom - 1, e.h * zoom - 1);
    if (isSel) {
      g.fillStyle = "#fff";
      g.setLineDash([]);
      for (const [hx, hy] of corners(e)) {
        g.fillRect(hx - 5, hy - 5, 10, 10);
        g.strokeRect(hx - 5, hy - 5, 10, 10);
      }
    }
    g.restore();
  }

  // 実寸
  const a = $<HTMLCanvasElement>("#d-actual");
  a.width = W;
  a.height = H;
  a.style.width = `${design.lenMm}mm`;
  a.getContext("2d")!.drawImage(small, 0, 0);

  $("#d-size-info").textContent = `${design.lenMm} × 12 mm（${W} × ${H} ドット）`;
  showWarning();
}

function line(g: CanvasRenderingContext2D, x0: number, y0: number, x1: number, y1: number) {
  g.beginPath();
  g.moveTo(x0 + 0.5, y0 + 0.5);
  g.lineTo(x1 + 0.5, y1 + 0.5);
  g.stroke();
}

type Corner = "nw" | "ne" | "sw" | "se";
function corners(e: El): [number, number, Corner][] {
  const x0 = e.x * zoom;
  const y0 = e.y * zoom;
  const x1 = (e.x + e.w) * zoom;
  const y1 = (e.y + e.h) * zoom;
  return [
    [x0, y0, "nw"],
    [x1, y0, "ne"],
    [x0, y1, "sw"],
    [x1, y1, "se"],
  ];
}

function showWarning() {
  const box = document.getElementById("d-warning");
  if (!box) return;
  const e = sel();
  const w = e && out?.warnings.get(e.id);
  box.hidden = !w;
  box.textContent = w ?? "";
}

// ---------- マウス操作 ----------

interface Drag {
  mode: "move" | Corner;
  id: string;
  sx: number;
  sy: number;
  orig: El;
  moved: boolean;
}
let drag: Drag | null = null;

function pointerDots(ev: PointerEvent): [number, number] {
  const r = stage().getBoundingClientRect();
  return [(ev.clientX - r.left) / zoom, (ev.clientY - r.top) / zoom];
}

function onDown(ev: PointerEvent) {
  if (ev.button !== 0) return;
  const r = stage().getBoundingClientRect();
  const px = ev.clientX - r.left;
  const py = ev.clientY - r.top;
  const [x, y] = [px / zoom, py / zoom];
  const cur = sel();
  // 角（選んでいる要素）
  if (cur) {
    for (const [hx, hy, c] of corners(cur)) {
      if (Math.abs(px - hx) <= 8 && Math.abs(py - hy) <= 8) {
        drag = { mode: c, id: cur.id, sx: x, sy: y, orig: clone(cur), moved: false };
        stage().setPointerCapture(ev.pointerId);
        return;
      }
    }
  }
  // 上にあるものから
  const hit = [...design.elements].reverse().find((e) => x >= e.x && x <= e.x + e.w && y >= e.y && y <= e.y + e.h);
  select(hit?.id ?? null);
  if (hit) {
    drag = { mode: "move", id: hit.id, sx: x, sy: y, orig: clone(hit), moved: false };
    stage().setPointerCapture(ev.pointerId);
  }
}

function onMove(ev: PointerEvent) {
  const c = stage();
  if (!drag) {
    // カーソルの形
    const r = c.getBoundingClientRect();
    const px = ev.clientX - r.left;
    const py = ev.clientY - r.top;
    const cur = sel();
    const corner = cur && corners(cur).find(([hx, hy]) => Math.abs(px - hx) <= 8 && Math.abs(py - hy) <= 8);
    if (corner) c.style.cursor = corner[2] === "nw" || corner[2] === "se" ? "nwse-resize" : "nesw-resize";
    else {
      const [x, y] = [px / zoom, py / zoom];
      c.style.cursor = design.elements.some((e) => x >= e.x && x <= e.x + e.w && y >= e.y && y <= e.y + e.h)
        ? "move"
        : "default";
    }
    return;
  }
  const e = design.elements.find((v) => v.id === drag!.id);
  if (!e) return;
  const [x, y] = pointerDots(ev);
  const dx = Math.round(x - drag.sx);
  const dy = Math.round(y - drag.sy);
  if (dx || dy) drag.moved = true;
  const o = drag.orig;
  const W = labelWidth(design);
  const tol = Math.max(1, Math.round(6 / zoom));
  if (drag.mode === "move") {
    const sx = snapCenter(o.x + dx, e.w, W, ev.altKey ? -1 : tol);
    const sy = snapCenter(o.y + dy, e.h, HEAD_DOTS, ev.altKey ? -1 : tol);
    e.x = sx.pos;
    e.y = sy.pos;
    guides = { x: sx.snapped, y: sy.snapped };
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
  guides = { x: false, y: false };
  if (moved) commit();
  else redraw();
}

function select(id: string | null) {
  if (selected === id) return;
  selected = id;
  renderLayers();
  renderProps();
  redraw();
}

// ---------- 追加 ----------

function add(e: El) {
  design.elements.push(e);
  selected = e.id;
  commit(true);
}

async function addImageFile(f: File) {
  if (!f.type.startsWith("image/")) {
    ctx.toast(`画像ではありません: ${f.name}`, true);
    return;
  }
  if (f.size > 4 * 1024 * 1024) {
    ctx.toast("4 MB までの画像にしてください", true);
    return;
  }
  const src = await new Promise<string>((res, rej) => {
    const r = new FileReader();
    r.onload = () => res(String(r.result));
    r.onerror = () => rej(r.error);
    r.readAsDataURL(f);
  });
  const svgText = f.type === "image/svg+xml" ? await f.text() : undefined;
  const aspect = await imageAspect(src, svgText);
  add(newImage(src, f.name, aspect, labelWidth(design)));
}

async function replaceImage(e: ImageEl, f: File) {
  const src = await new Promise<string>((res) => {
    const r = new FileReader();
    r.onload = () => res(String(r.result));
    r.readAsDataURL(f);
  });
  const svgText = f.type === "image/svg+xml" ? await f.text() : undefined;
  e.src = src;
  e.name = f.name;
  e.aspect = await imageAspect(src, svgText);
  if (e.keepAspect) e.w = Math.max(4, Math.round(e.h * e.aspect));
  commit(true);
}

function pickFile(onPick: (f: File) => void) {
  const input = el("input", { type: "file", accept: "image/svg+xml,image/png,image/jpeg,image/webp,image/gif" });
  input.onchange = () => {
    const f = input.files?.[0];
    if (f) onPick(f);
  };
  input.click();
}

// ---------- レイヤー ----------

const KIND_ICON: Record<El["kind"], string> = { text: "T", qr: "▦", image: "🖼", rect: "▭" };

function renderLayers() {
  const list = $("#d-layers");
  const items = [...design.elements].reverse().map((e) => {
    const li = el(
      "li",
      { class: e.id === selected ? "current" : "", title: "クリックで選ぶ" },
      el("span", { class: "kind" }, KIND_ICON[e.kind]),
      el("span", { class: "name" }, elementTitle(e)),
    );
    li.onclick = () => select(e.id);
    return li;
  });
  list.replaceChildren(...items);
  if (!items.length) list.append(el("li", { class: "empty" }, "まだ何もありません"));
}

function moveLayer(id: string, dir: 1 | -1) {
  const i = design.elements.findIndex((e) => e.id === id);
  const j = i + dir;
  if (i < 0 || j < 0 || j >= design.elements.length) return;
  const arr = design.elements;
  [arr[i], arr[j]] = [arr[j]!, arr[i]!];
  commit();
}

function duplicate() {
  const e = sel();
  if (!e) return;
  const c = { ...clone(e), id: newId(), x: e.x + 8, y: e.y + 8 };
  add(c);
}

function remove() {
  const e = sel();
  if (!e) return;
  design.elements = design.elements.filter((v) => v.id !== e.id);
  selected = null;
  commit(true);
}

// ---------- プロパティ ----------

let typingTimer = 0;
/** 入力中は描き直しだけ、少し止まったら確定 */
function changed(rebuildProps = false) {
  redraw();
  clearTimeout(typingTimer);
  typingTimer = window.setTimeout(() => commit(rebuildProps), 500);
}

function field(label: string, input: HTMLElement, hint?: string) {
  return el("label", { class: "field" }, el("span", {}, label), input, ...(hint ? [el("small", {}, hint)] : []));
}

function num(value: number, onInput: (v: number) => void, opts: { min?: number; max?: number; step?: number } = {}) {
  const i = el("input", { type: "number", value: String(value) });
  if (opts.min !== undefined) i.min = String(opts.min);
  if (opts.max !== undefined) i.max = String(opts.max);
  i.step = String(opts.step ?? 1);
  i.oninput = () => {
    const v = parseFloat(i.value);
    if (Number.isFinite(v)) {
      onInput(v);
      changed();
    }
  };
  return i;
}

function range(value: number, min: number, max: number, step: number, onInput: (v: number) => void) {
  const i = el("input", { type: "range", min: String(min), max: String(max), step: String(step), value: String(value) });
  i.oninput = () => {
    onInput(parseFloat(i.value));
    changed();
  };
  return i;
}

function check(label: string, value: boolean, onChange: (v: boolean) => void, rebuild = false) {
  const i = el("input", { type: "checkbox", checked: value });
  i.onchange = () => {
    onChange(i.checked);
    redraw();
    commit(rebuild);
  };
  return el("label", { class: "check" }, i, " " + label);
}

function select_<T extends string>(value: T, options: [T, string][], onChange: (v: T) => void, rebuild = false) {
  const s = el("select", {}, ...options.map(([v, l]) => el("option", { value: v, selected: v === value }, l)));
  s.onchange = () => {
    onChange(s.value as T);
    redraw();
    commit(rebuild);
  };
  return s;
}

function segmented<T extends string>(value: T, options: [T, string, string][], onChange: (v: T) => void) {
  const box = el("div", { class: "segmented" });
  for (const [v, l, title] of options) {
    const b = el("button", { type: "button", class: v === value ? "on" : "", title }, l);
    b.onclick = () => {
      onChange(v);
      box.querySelectorAll("button").forEach((x) => x.classList.toggle("on", x === b));
      redraw();
      commit();
    };
    box.append(b);
  }
  return box;
}

function button(label: string, onClick: () => void, title = "", cls = "") {
  const b = el("button", { type: "button", title, class: cls }, label);
  b.onclick = onClick;
  return b;
}

/** 位置と大きさ（mm）。ドラッグ中に値だけ書き換えるため id を付ける */
function geometry(e: El) {
  const mk = (key: "x" | "y" | "w" | "h", label: string) => {
    const i = num(dotsToMm(e[key]), (v) => (e[key] = Math.max(key === "w" || key === "h" ? 4 : -999, mmToDots(v))), {
      step: 0.5,
    });
    i.id = `d-geo-${key}`;
    return el("label", { class: "mini" }, el("span", {}, label), i);
  };
  return el(
    "div",
    { class: "geometry" },
    el("div", { class: "row4" }, mk("x", "X"), mk("y", "Y"), mk("w", "幅"), mk("h", "高さ")),
    el("small", {}, "単位は mm（8 ドット = 1 mm）。ラベルは縦 12 mm。"),
  );
}

function updateGeometryInputs() {
  const e = sel();
  if (!e) return;
  for (const k of ["x", "y", "w", "h"] as const) {
    const i = document.getElementById(`d-geo-${k}`) as HTMLInputElement | null;
    if (i && document.activeElement !== i) i.value = String(dotsToMm(e[k]));
  }
}

function alignButtons(e: El) {
  const W = labelWidth(design);
  // 左右の端は、印刷できる範囲の端にそろえる
  const { start, end } = unprintable();
  const set = (f: () => void) => () => {
    f();
    updateGeometryInputs();
    commit();
  };
  return el(
    "div",
    { class: "align-grid" },
    button("⇤", set(() => (e.x = start)), "左端へ"),
    button("↔", set(() => (e.x = Math.round((W - e.w) / 2))), "左右の真ん中へ"),
    button("⇥", set(() => (e.x = W - end - e.w)), "右端へ"),
    button("⤒", set(() => (e.y = 0)), "上端へ"),
    button("↕", set(() => (e.y = Math.round((HEAD_DOTS - e.h) / 2))), "上下の真ん中へ"),
    button("⤓", set(() => (e.y = HEAD_DOTS - e.h)), "下端へ"),
    button(
      "全体",
      set(() => Object.assign(e, { x: start, y: 0, w: W - start - end, h: HEAD_DOTS })),
      "ラベルいっぱいに広げる（印刷されない端は除く）",
    ),
    button(
      "高さ",
      set(() => Object.assign(e, { y: 0, h: HEAD_DOTS })),
      "高さをラベルいっぱいに",
    ),
  );
}

function renderProps() {
  const box = $("#d-props");
  const e = sel();
  if (!e) {
    box.replaceChildren(
      el("h3", {}, "ラベル"),
      el(
        "p",
        { class: "hint" },
        "左の「＋」から文字・QR・画像を追加します。ラベルの上のものをクリックすると、ここで細かく調整できます。",
      ),
      el(
        "ul",
        { class: "hint keys" },
        el("li", {}, "ドラッグで移動、四隅で大きさ変更（Shift で比率を保つ）"),
        el("li", {}, "真ん中に近づけると吸い付きます（Alt で吸い付かない）"),
        el("li", {}, "矢印キーで 1 ドット、Shift＋矢印で 1 mm"),
        el("li", {}, "Delete で削除、Ctrl+D で複製、Ctrl+Z で元に戻す"),
        el("li", {}, "画像ファイルはドロップや Ctrl+V でも追加できます"),
      ),
    );
    return;
  }
  const parts: Node[] = [];
  const title = { text: "テキスト", qr: "QR コード", image: "画像", rect: e.kind === "rect" && e.fill ? "線・塗り" : "枠" }[
    e.kind
  ];
  parts.push(el("h3", {}, title));
  const warn = el("p", { class: "warn", id: "d-warning", hidden: true });
  parts.push(warn);

  if (e.kind === "text") {
    const ta = el("textarea", { rows: 3, value: e.text, id: "d-text" });
    onTextInput(ta, () => {
      e.text = ta.value;
      renderLayers();
      changed();
    });
    parts.push(field("文字（改行で複数行）", ta));
    parts.push(
      field(
        "フォント",
        select_(
          e.font,
          FONTS.map((f) => [f.value, f.label] as [string, string]),
          (v) => (e.font = v),
        ),
      ),
    );
    parts.push(
      field(
        e.fit ? "大きさの上限（ドット）" : "大きさ（ドット）",
        num(e.size, (v) => (e.size = Math.max(6, Math.min(96, v))), { min: 6, max: 96 }),
        "8 ドット = 1 mm。12 mm のラベルなら 1 行 60〜80、4 行で 20 前後",
      ),
    );
    parts.push(
      el(
        "div",
        { class: "checks" },
        check("太字", e.bold, (v) => (e.bold = v)),
        check("枠に合わせて縮める", e.fit, (v) => (e.fit = v), true),
      ),
    );
    parts.push(
      field(
        "揃え",
        segmented(
          e.align,
          [
            ["left", "左", "左揃え"],
            ["center", "中", "中央揃え"],
            ["right", "右", "右揃え"],
          ],
          (v) => (e.align = v),
        ),
      ),
    );
    parts.push(field("行の間隔", range(e.lineHeight, 0.8, 1.6, 0.05, (v) => (e.lineHeight = v))));
    parts.push(field("線の太さ", range(e.threshold, 60, 230, 5, (v) => (e.threshold = v)), "右ほど太く。小さい文字がかすれるときに"));
  } else if (e.kind === "qr") {
    const ta = el("textarea", { rows: 3, value: e.text });
    onTextInput(ta, () => {
      e.text = ta.value;
      renderLayers();
      changed();
    });
    parts.push(field("中身（URL・文字）", ta, "長いほどマスが細かくなります。12 mm なら英数字 30 文字くらいまでが読みやすい"));
    parts.push(
      field(
        "誤り訂正",
        select_(
          e.ec,
          [
            ["L", "L（7%・いちばん粗い）"],
            ["M", "M（15%・ふつう）"],
            ["Q", "Q（25%）"],
            ["H", "H（30%・汚れに強い）"],
          ],
          (v) => (e.ec = v),
        ),
      ),
    );
  } else if (e.kind === "image") {
    parts.push(
      el(
        "div",
        { class: "row" },
        el("span", { class: "filename", title: e.name }, e.name || "画像"),
        button("置き換え…", () => pickFile((f) => void replaceImage(e, f))),
      ),
    );
    parts.push(
      field(
        "白黒にする方法",
        select_(
          e.mode,
          [
            ["threshold", "くっきり（ロゴ・線画・SVG）"],
            ["dither", "写真（点の濃淡）"],
          ],
          (v) => (e.mode = v),
        ),
      ),
    );
    parts.push(field("濃さ", range(e.threshold, 30, 230, 5, (v) => (e.threshold = v)), "右ほど黒く"));
    parts.push(
      el(
        "div",
        { class: "checks" },
        check("比率を保つ", e.keepAspect, (v) => (e.keepAspect = v)),
        button("元の比率に戻す", () => {
          e.w = Math.max(4, Math.round(e.h * e.aspect));
          updateGeometryInputs();
          commit();
        }),
      ),
    );
  } else {
    parts.push(el("div", { class: "checks" }, check("塗りつぶす", e.fill, (v) => (e.fill = v), true)));
    if (!e.fill) parts.push(field("線の太さ（ドット）", num(e.stroke, (v) => (e.stroke = Math.max(1, v)), { min: 1, max: 40 })));
    parts.push(field("角の丸み（ドット）", num(e.radius, (v) => (e.radius = Math.max(0, v)), { min: 0, max: 48 })));
  }
  if (e.kind !== "rect") parts.push(el("div", { class: "checks" }, check("白抜き（枠の中を反転）", e.invert, (v) => (e.invert = v))));

  parts.push(el("h4", {}, "位置と大きさ"));
  parts.push(geometry(e));
  parts.push(alignButtons(e));

  parts.push(el("h4", {}, "重なり"));
  parts.push(
    el(
      "div",
      { class: "row" },
      button("前へ", () => moveLayer(e.id, 1), "上に重ねる"),
      button("後ろへ", () => moveLayer(e.id, -1), "下に回す"),
      button("複製", duplicate, "Ctrl+D"),
      button("削除", remove, "Delete", "danger"),
    ),
  );
  box.replaceChildren(...parts);
  showWarning();
}

// ---------- サイズ ----------

function syncSizeUi() {
  const s = $<HTMLSelectElement>("#d-size");
  const preset = SIZES.includes(design.lenMm);
  s.value = preset ? String(design.lenMm) : "custom";
  const c = $<HTMLInputElement>("#d-len");
  c.hidden = preset;
  c.value = String(design.lenMm);
}

function setLength(mm: number) {
  if (!Number.isFinite(mm) || mm < 5 || mm > 200) return;
  design.lenMm = mm;
  commit();
}

// ---------- テンプレート ----------

function loadTemplates(): Record<string, Design> {
  try {
    return JSON.parse(localStorage.getItem(TEMPLATES) ?? "{}") as Record<string, Design>;
  } catch {
    return {};
  }
}

function renderTemplates() {
  const s = $<HTMLSelectElement>("#d-tpl");
  const names = Object.keys(loadTemplates()).sort((a, b) => a.localeCompare(b, "ja"));
  const mine = el("optgroup", { label: "保存したもの" }, ...names.map((n) => el("option", { value: n }, n)));
  if (!names.length) mine.append(el("option", { value: "", disabled: true }, "（まだありません）"));
  s.replaceChildren(
    el("option", { value: "" }, "テンプレートを開く…"),
    el("optgroup", { label: "見本" }, ...SAMPLES.map((x) => el("option", { value: "sample:" + x.key }, "見本: " + x.name))),
    mine,
  );
  $<HTMLButtonElement>("#d-tpl-del").disabled = true;
}

function saveTemplate() {
  const input = $<HTMLInputElement>("#d-tpl-name");
  const name = input.value.trim();
  if (!name) {
    input.focus();
    ctx.toast("テンプレートの名前を入れてください", true);
    return;
  }
  const all = loadTemplates();
  all[name] = clone(design);
  try {
    localStorage.setItem(TEMPLATES, JSON.stringify(all));
  } catch {
    ctx.toast("保存できませんでした（画像が大きすぎるかもしれません）", true);
    return;
  }
  input.value = "";
  renderTemplates();
  ctx.toast(`「${name}」を保存しました`);
}

// ---------- 印刷 ----------

async function print() {
  if (!out) draw();
  const r = out!;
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

// ---------- キー・貼り付け・ドロップ ----------

function typing(t: EventTarget | null) {
  return t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement;
}

function onKey(ev: KeyboardEvent) {
  if (!active || typing(ev.target) || document.querySelector("dialog[open]")) return;
  const mod = ev.ctrlKey || ev.metaKey;
  if (mod && ev.key.toLowerCase() === "z") {
    ev.preventDefault();
    if (ev.shiftKey) redo();
    else undo();
    return;
  }
  if (mod && ev.key.toLowerCase() === "y") {
    ev.preventDefault();
    redo();
    return;
  }
  const e = sel();
  if (!e) return;
  if (mod && ev.key.toLowerCase() === "d") {
    ev.preventDefault();
    duplicate();
    return;
  }
  if (ev.key === "Delete" || ev.key === "Backspace") {
    ev.preventDefault();
    remove();
    return;
  }
  if (ev.key === "Escape") {
    select(null);
    return;
  }
  const step = ev.shiftKey ? 8 : 1;
  const d: Record<string, [number, number]> = {
    ArrowLeft: [-step, 0],
    ArrowRight: [step, 0],
    ArrowUp: [0, -step],
    ArrowDown: [0, step],
  };
  const m = d[ev.key];
  if (m) {
    ev.preventDefault();
    e.x += m[0];
    e.y += m[1];
    updateGeometryInputs();
    changed();
  }
}

function onPaste(ev: ClipboardEvent) {
  if (!active || typing(ev.target)) return;
  const items = ev.clipboardData?.items;
  if (!items) return;
  for (const it of items) {
    if (it.kind === "file") {
      const f = it.getAsFile();
      if (f && f.type.startsWith("image/")) {
        ev.preventDefault();
        void addImageFile(f);
        return;
      }
    }
  }
  const text = ev.clipboardData?.getData("text/plain")?.trim();
  if (text) {
    ev.preventDefault();
    const W = labelWidth(design);
    if (/^https?:\/\//i.test(text) && !text.includes("\n")) {
      add({ ...(newElement("qr", W) as Extract<El, { kind: "qr" }>), text });
    } else {
      const t = newElement("text", W) as Extract<El, { kind: "text" }>;
      add({ ...t, text });
    }
  }
}

// ---------- 起動 ----------

/** 以前の版の、まだ何も触っていない最初のデザイン（「テキスト」だけ） */
function isUntouchedDefault(d: Design): boolean {
  const e = d.elements[0];
  return d.elements.length === 1 && e?.kind === "text" && e.text === "テキスト";
}

export function initDesigner(c: Ctx) {
  ctx = c;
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
  design = restored;
  history = [JSON.stringify(design)];
  hIndex = 0;
  // 初めて開いたときは見本から始める（何ができるか一目でわかるように）
  if (first) {
    void SAMPLES[0]!.make().then((d) => {
      design = d;
      history = [JSON.stringify(design)];
      hIndex = 0;
      selected = null;
      save();
      syncSizeUi();
      updateUndo();
      renderLayers();
      renderProps();
      redraw();
    });
  }

  setOnAssetReady(redraw);

  // 追加
  $("#d-add-text").onclick = () => add(newElement("text", labelWidth(design)));
  $("#d-add-qr").onclick = () => add(newElement("qr", labelWidth(design)));
  $("#d-add-image").onclick = () => pickFile((f) => void addImageFile(f));
  $("#d-add-rect").onclick = () => add(newElement("rect", labelWidth(design)));
  $("#d-add-line").onclick = () => add(newElement("line", labelWidth(design)));

  // サイズ・表示
  const size = $<HTMLSelectElement>("#d-size");
  size.onchange = () => {
    const custom = size.value === "custom";
    $<HTMLInputElement>("#d-len").hidden = !custom;
    if (!custom) setLength(parseInt(size.value, 10));
    else $<HTMLInputElement>("#d-len").focus();
  };
  $<HTMLInputElement>("#d-len").onchange = (ev) => setLength(parseFloat((ev.target as HTMLInputElement).value));
  const zoomSel = $<HTMLSelectElement>("#d-zoom");
  zoomSel.onchange = () => {
    zoomSetting = zoomSel.value === "fit" ? "fit" : parseInt(zoomSel.value, 10);
    redraw();
  };
  $<HTMLInputElement>("#d-margin").onchange = (ev) => {
    showMargin = (ev.target as HTMLInputElement).checked;
    redraw();
  };
  $("#d-undo").onclick = undo;
  $("#d-redo").onclick = redo;
  $("#d-clear").onclick = () => {
    if (!design.elements.length) return;
    design.elements = [];
    selected = null;
    commit(true);
    ctx.toast("すべて消しました（Ctrl+Z で戻せます）");
  };

  // テンプレート
  const tpl = $<HTMLSelectElement>("#d-tpl");
  tpl.onchange = async () => {
    const sample = SAMPLES.find((x) => "sample:" + x.key === tpl.value);
    $<HTMLButtonElement>("#d-tpl-del").disabled = !tpl.value || !!sample;
    if (sample) {
      design = await sample.make();
      selected = null;
      syncSizeUi();
      commit(true);
      ctx.toast(`見本「${sample.name}」を開きました（Ctrl+Z で前に戻せます）`);
      tpl.value = "";
      return;
    }
    const d = sanitize(loadTemplates()[tpl.value]);
    if (!d) return;
    design = clone(d);
    selected = null;
    syncSizeUi();
    commit(true);
    $<HTMLInputElement>("#d-tpl-name").value = tpl.value;
    ctx.toast(`「${tpl.value}」を開きました`);
  };
  $("#d-tpl-save").onclick = saveTemplate;
  $<HTMLInputElement>("#d-tpl-name").onkeydown = (ev) => {
    if (ev.key === "Enter") saveTemplate();
  };
  $("#d-tpl-del").onclick = () => {
    const name = tpl.value;
    if (!name) return;
    const all = loadTemplates();
    delete all[name];
    localStorage.setItem(TEMPLATES, JSON.stringify(all));
    renderTemplates();
    ctx.toast(`「${name}」をテンプレートから外しました`);
  };

  // 印刷
  $("#d-print").onclick = () => void print();

  // マウス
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

  // ドロップ
  const wrap = $("#d-stage-wrap");
  wrap.addEventListener("dragover", (ev) => {
    ev.preventDefault();
    wrap.classList.add("drop");
  });
  wrap.addEventListener("dragleave", () => wrap.classList.remove("drop"));
  wrap.addEventListener("drop", (ev) => {
    ev.preventDefault();
    wrap.classList.remove("drop");
    for (const f of ev.dataTransfer?.files ?? []) void addImageFile(f);
  });

  document.addEventListener("keydown", onKey);
  document.addEventListener("paste", onPaste);
  new ResizeObserver(() => active && zoomSetting === "fit" && redraw()).observe(wrap);

  syncSizeUi();
  updateUndo();
  renderLayers();
  renderProps();
  renderTemplates();
}

/** 設定（印刷位置の調整など）が変わったとき */
export function designerSettingsChanged() {
  if (active) redraw();
}

/** 画面を切り替えたとき */
export function showDesigner(on: boolean) {
  active = on;
  if (on) redraw();
}
