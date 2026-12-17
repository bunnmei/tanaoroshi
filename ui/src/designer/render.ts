// デザイン → 印刷する 1bit 画像（読む向き、w × 96 ドット）
import { api } from "../api";
import { dither, fitFontSize, grayFromRGBA, qrCells, threshold } from "./bitmap";
import { HEAD_DOTS, labelWidth, withOsFallback, type Design, type El, type ImageEl, type QrEl, type TextEl } from "./model";

export interface Rendered {
  w: number;
  h: number;
  /** w*h、1＝黒 */
  bits: Uint8Array;
  /** 要素ごとの注意（QR が入らない など） */
  warnings: Map<string, string>;
}

// ---------- 読み込みに時間がかかるもの（画像・QR）のキャッシュ ----------

type Qr = { size: number; modules: number[] } | { error: string };
const images = new Map<string, HTMLImageElement | "loading" | "error">();
const qrs = new Map<string, Qr | "loading">();
let onAssetReady: () => void = () => {};

/** 画像や QR が用意できたら呼ばれる（描き直すため） */
export function setOnAssetReady(f: () => void) {
  onAssetReady = f;
}

function image(src: string): HTMLImageElement | null | "error" {
  const v = images.get(src);
  if (v === "error") return "error";
  if (v && v !== "loading") return v;
  if (!v) {
    images.set(src, "loading");
    const img = new Image();
    img.onload = () => {
      images.set(src, img);
      onAssetReady();
    };
    img.onerror = () => {
      images.set(src, "error");
      onAssetReady();
    };
    img.src = src;
  }
  return null;
}

function qr(text: string, ec: string): Qr | null {
  const key = ec + "\u0000" + text;
  const v = qrs.get(key);
  if (v && v !== "loading") return v;
  if (!v) {
    qrs.set(key, "loading");
    api
      .qrMatrix(text, ec)
      .then((m) => qrs.set(key, m))
      .catch((e) => qrs.set(key, { error: String(e) }))
      .finally(() => onAssetReady());
  }
  return null;
}

// ---------- 描画 ----------

let layer: HTMLCanvasElement | null = null;
function layerCtx(w: number, h: number): CanvasRenderingContext2D {
  layer ??= document.createElement("canvas");
  if (layer.width !== w || layer.height !== h) {
    layer.width = w;
    layer.height = h;
  }
  const ctx = layer.getContext("2d", { willReadFrequently: true })!;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, w, h);
  return ctx;
}

function fontString(e: TextEl, size: number): string {
  return `${e.bold ? "bold " : ""}${size}px ${withOsFallback(e.font)}`;
}

/** 枠（整数に丸めてラベルの中に切り詰めたもの） */
function clip(e: El, W: number, H: number) {
  const x0 = Math.max(0, Math.round(e.x));
  const y0 = Math.max(0, Math.round(e.y));
  const x1 = Math.min(W, Math.round(e.x + e.w));
  const y1 = Math.min(H, Math.round(e.y + e.h));
  return { x0, y0, x1, y1, w: Math.max(0, x1 - x0), h: Math.max(0, y1 - y0) };
}

/** 文字を描くときの大きさ（自動で縮める場合も含む） */
function textSize(ctx: CanvasRenderingContext2D, e: TextEl): number {
  const lines = e.text.split("\n");
  if (!e.fit) return e.size;
  return fitFontSize(lines, e.w, e.h, e.size, e.lineHeight, (l, s) => {
    ctx.font = fontString(e, s);
    return ctx.measureText(l).width;
  });
}

function drawText(ctx: CanvasRenderingContext2D, e: TextEl) {
  const lines = e.text.split("\n");
  const size = textSize(ctx, e);
  ctx.save();
  ctx.beginPath();
  ctx.rect(e.x, e.y, e.w, e.h);
  ctx.clip();
  if (e.invert) {
    ctx.fillStyle = "#000";
    ctx.fillRect(e.x, e.y, e.w, e.h);
  }
  ctx.fillStyle = e.invert ? "#fff" : "#000";
  ctx.font = fontString(e, size);
  ctx.textAlign = e.align;
  ctx.textBaseline = "middle";
  const lh = size * e.lineHeight;
  const top = e.y + (e.h - lh * lines.length) / 2 + lh / 2;
  const x = e.align === "left" ? e.x : e.align === "right" ? e.x + e.w : e.x + e.w / 2;
  lines.forEach((l, i) => ctx.fillText(l, x, top + i * lh));
  ctx.restore();
}

function drawRect(ctx: CanvasRenderingContext2D, e: Extract<El, { kind: "rect" }>) {
  const r = Math.max(0, Math.min(e.radius, e.w / 2, e.h / 2));
  ctx.fillStyle = "#000";
  ctx.strokeStyle = "#000";
  if (e.fill) {
    ctx.beginPath();
    ctx.roundRect(e.x, e.y, e.w, e.h, r);
    ctx.fill();
  } else {
    const t = Math.max(1, e.stroke);
    ctx.lineWidth = t;
    ctx.beginPath();
    ctx.roundRect(e.x + t / 2, e.y + t / 2, e.w - t, e.h - t, Math.max(0, r - t / 2));
    ctx.stroke();
  }
}

/** 画像を枠に描く（比率を保つなら枠の中に収めて真ん中へ）。描いた範囲を返す */
function drawImage(ctx: CanvasRenderingContext2D, e: ImageEl, img: HTMLImageElement) {
  let w = e.w;
  let h = e.h;
  if (e.keepAspect) {
    if (w / h > e.aspect) w = h * e.aspect;
    else h = w / e.aspect;
  }
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(img, e.x + (e.w - w) / 2, e.y + (e.h - h) / 2, w, h);
}

/** 白黒にした結果を全体へ重ねる。overwrite なら枠の中を置き換える（白抜き用） */
function merge(out: Uint8Array, W: number, part: Uint8Array, r: ReturnType<typeof clip>, overwrite: boolean) {
  for (let y = 0; y < r.h; y++) {
    for (let x = 0; x < r.w; x++) {
      const v = part[y * r.w + x]!;
      const i = (r.y0 + y) * W + r.x0 + x;
      if (overwrite) out[i] = v;
      else if (v) out[i] = 1;
    }
  }
}

function renderQr(out: Uint8Array, W: number, H: number, e: QrEl, warnings: Map<string, string>) {
  if (!e.text) return warnings.set(e.id, "QR の中身が空です");
  const q = qr(e.text, e.ec);
  if (!q) return;
  if ("error" in q) return warnings.set(e.id, q.error);
  const { m, dx, dy } = qrCells(q.size, Math.round(e.w), Math.round(e.h));
  if (m < 1) return warnings.set(e.id, `枠が小さすぎます（QR は ${q.size} マス。${q.size} ドット以上必要）`);
  if (m < 2) warnings.set(e.id, "1 マス 1 ドットです。スマホで読めないことがあります（2〜3 ドット以上推奨）");
  const set = (x: number, y: number, v: number) => {
    if (x >= 0 && y >= 0 && x < W && y < H) out[y * W + x] = v;
  };
  const ox = Math.round(e.x) + dx;
  const oy = Math.round(e.y) + dy;
  if (e.invert) {
    for (let y = Math.round(e.y); y < Math.round(e.y + e.h); y++)
      for (let x = Math.round(e.x); x < Math.round(e.x + e.w); x++) set(x, y, 1);
  }
  for (let j = 0; j < q.size; j++) {
    for (let i = 0; i < q.size; i++) {
      if (!q.modules[j * q.size + i]) continue;
      for (let yy = 0; yy < m; yy++) for (let xx = 0; xx < m; xx++) set(ox + i * m + xx, oy + j * m + yy, e.invert ? 0 : 1);
    }
  }
}

export function render(d: Design): Rendered {
  const W = labelWidth(d);
  const H = HEAD_DOTS;
  const out = new Uint8Array(W * H);
  const warnings = new Map<string, string>();
  for (const e of d.elements) {
    if (e.kind === "qr") {
      renderQr(out, W, H, e, warnings);
      continue;
    }
    const r = clip(e, W, H);
    if (r.w === 0 || r.h === 0) {
      warnings.set(e.id, "ラベルの外にあります");
      continue;
    }
    const ctx = layerCtx(W, H);
    let t = 128;
    let useDither = false;
    if (e.kind === "text") {
      drawText(ctx, e);
      t = e.threshold;
    } else if (e.kind === "rect") {
      drawRect(ctx, e);
    } else {
      const img = image(e.src);
      if (img === "error") {
        warnings.set(e.id, "画像を読み込めません");
        continue;
      }
      if (!img) continue;
      drawImage(ctx, e, img);
      t = e.threshold;
      useDither = e.mode === "dither";
    }
    const data = ctx.getImageData(r.x0, r.y0, r.w, r.h).data;
    const gray = grayFromRGBA(data, r.w, r.h);
    let part = useDither ? dither(gray, r.w, r.h, t - 128) : threshold(gray, t);
    // 画像の白抜きは、描いたあとで反転（文字は描くときに反転済み）
    if (e.invert && e.kind === "image") part = part.map((v) => 1 - v);
    if (e.invert && e.kind === "rect") part = part.map((v) => 1 - v);
    merge(out, W, part, r, e.invert);
  }
  return { w: W, h: H, bits: out, warnings };
}

/** SVG / 画像ファイルの 横/縦 を調べる */
export async function imageAspect(src: string, svgText?: string): Promise<number> {
  if (svgText) {
    const doc = new DOMParser().parseFromString(svgText, "image/svg+xml");
    const svg = doc.documentElement;
    const vb = svg.getAttribute("viewBox")?.split(/[\s,]+/).map(Number);
    if (vb && vb.length === 4 && vb[2]! > 0 && vb[3]! > 0) return vb[2]! / vb[3]!;
    const w = parseFloat(svg.getAttribute("width") ?? "");
    const h = parseFloat(svg.getAttribute("height") ?? "");
    if (w > 0 && h > 0) return w / h;
  }
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => resolve(img.naturalWidth > 0 && img.naturalHeight > 0 ? img.naturalWidth / img.naturalHeight : 1);
    img.onerror = () => resolve(1);
    img.src = src;
  });
}
