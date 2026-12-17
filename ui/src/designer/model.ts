// ラベル作成画面のデータ。座標と大きさはすべてドット（8 ドット = 1 mm）、読む向き（横＝ラベルの長さ）。

export const HEAD_DOTS = 96; // Q30 のヘッド幅 ＝ ラベルの高さ（12 mm）

interface Base {
  id: string;
  x: number;
  y: number;
  w: number;
  h: number;
  /** 枠の中を白黒反転（白抜き） */
  invert: boolean;
}

export interface TextEl extends Base {
  kind: "text";
  text: string;
  font: string;
  /** 文字の大きさ（ドット） */
  size: number;
  bold: boolean;
  align: "left" | "center" | "right";
  /** 枠に収まるように自動で小さくする */
  fit: boolean;
  lineHeight: number;
  /** 太さ（2 値化のしきい値。大きいほど太い） */
  threshold: number;
}

export interface QrEl extends Base {
  kind: "qr";
  text: string;
  ec: "L" | "M" | "Q" | "H";
}

export interface ImageEl extends Base {
  kind: "image";
  /** data: URL（SVG / PNG / JPEG など） */
  src: string;
  name: string;
  /** 元の 横/縦 */
  aspect: number;
  keepAspect: boolean;
  mode: "threshold" | "dither";
  threshold: number;
}

export interface RectEl extends Base {
  kind: "rect";
  fill: boolean;
  /** 線の太さ（ドット。fill のときは使わない） */
  stroke: number;
  radius: number;
}

export type El = TextEl | QrEl | ImageEl | RectEl;
export type Kind = El["kind"];

export interface Design {
  /** ラベルの長さ（mm） */
  lenMm: number;
  elements: El[];
}

/** 書体。値は保存されるので変えない（Noto が無い OS の書体は render.ts の withOsFallback で足す） */
export const FONTS = [
  { value: '"Noto Sans CJK JP", sans-serif', label: "ゴシック" },
  { value: '"Noto Serif CJK JP", serif', label: "明朝" },
  { value: '"Noto Sans Mono CJK JP", monospace', label: "等幅" },
  { value: '"Liberation Sans Narrow", "Noto Sans CJK JP", sans-serif', label: "細め英字" },
];

/** Noto が無い OS（Windows・macOS）で使う日本語の書体。保存した値はそのままに、描くときだけ足す */
const OS_FALLBACK: Record<string, string> = {
  "sans-serif": '"Hiragino Sans", "Yu Gothic", "Meiryo"',
  serif: '"Hiragino Mincho ProN", "Yu Mincho"',
  monospace: '"Osaka-Mono", "MS Gothic"',
};

export function withOsFallback(font: string): string {
  const m = /,\s*(sans-serif|serif|monospace)\s*$/.exec(font);
  if (!m) return font;
  return `${font.slice(0, m.index)}, ${OS_FALLBACK[m[1]!]}, ${m[1]}`;
}

export function labelWidth(d: Design): number {
  return Math.max(8, Math.round(d.lenMm * 8));
}

let seq = 0;
export function newId(): string {
  seq += 1;
  return `e${Date.now().toString(36)}${seq}`;
}

/** 新しい要素（ラベルの真ん中あたりに置く） */
export function newElement(kind: "text" | "qr" | "rect" | "line", labelW: number): El {
  const base = { id: newId(), invert: false };
  switch (kind) {
    case "text": {
      const w = Math.min(labelW - 16, 200);
      return {
        ...base,
        kind: "text",
        x: Math.round((labelW - w) / 2),
        y: 24,
        w,
        h: 48,
        text: "テキスト",
        font: FONTS[0]!.value,
        size: 32,
        bold: true,
        align: "center",
        fit: true,
        lineHeight: 1.1,
        threshold: 128,
      };
    }
    case "qr":
      return { ...base, kind: "qr", x: 8, y: 8, w: 80, h: 80, text: "https://example.com", ec: "M" };
    case "rect":
      return { ...base, kind: "rect", x: 4, y: 4, w: labelW - 8, h: HEAD_DOTS - 8, fill: false, stroke: 3, radius: 8 };
    case "line":
      return { ...base, kind: "rect", x: 8, y: HEAD_DOTS / 2 - 1, w: labelW - 16, h: 2, fill: true, stroke: 2, radius: 0 };
  }
}

/** 画像の要素：高さいっぱいに、比率を保って置く */
export function newImage(src: string, name: string, aspect: number, labelW: number): ImageEl {
  const a = aspect > 0 && Number.isFinite(aspect) ? aspect : 1;
  let h = HEAD_DOTS - 8;
  let w = Math.round(h * a);
  if (w > labelW - 8) {
    w = labelW - 8;
    h = Math.round(w / a);
  }
  const svg = src.startsWith("data:image/svg");
  return {
    id: newId(),
    kind: "image",
    x: Math.round((labelW - w) / 2),
    y: Math.round((HEAD_DOTS - h) / 2),
    w,
    h,
    invert: false,
    src,
    name,
    aspect: a,
    keepAspect: true,
    // 線画（SVG）はくっきり、写真はディザ
    mode: svg ? "threshold" : "dither",
    threshold: 128,
  };
}

/** 一覧に出す名前 */
export function elementTitle(e: El): string {
  switch (e.kind) {
    case "text":
      return (e.text.split("\n")[0] || "（空のテキスト）").slice(0, 24);
    case "qr":
      return "QR: " + e.text.slice(0, 20);
    case "image":
      return e.name || "画像";
    case "rect":
      return e.fill ? (e.h <= 4 || e.w <= 4 ? "線" : "塗りつぶし") : "枠";
  }
}

export function clone<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T;
}

/** 読み込んだデータを、足りない項目を補って使える形にする（古い保存データ向け） */
export function sanitize(d: unknown): Design | null {
  if (!d || typeof d !== "object") return null;
  const o = d as Partial<Design>;
  if (typeof o.lenMm !== "number" || !Array.isArray(o.elements)) return null;
  const elements = o.elements.filter(
    (e): e is El =>
      !!e && typeof e === "object" && ["text", "qr", "image", "rect"].includes((e as El).kind) &&
      [e.x, e.y, e.w, e.h].every((n) => typeof n === "number"),
  );
  return { lenMm: Math.min(200, Math.max(5, o.lenMm)), elements: elements.map((e) => ({ ...e, id: e.id || newId() })) };
}

export function emptyDesign(lenMm: number): Design {
  return { lenMm, elements: [] };
}
