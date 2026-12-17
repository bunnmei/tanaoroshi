// ラベル作成画面の、Canvas に依存しない計算（テストできるように分けてある）

/** RGBA を白の上に重ねたときの明るさ（0＝黒 … 255＝白） */
export function grayFromRGBA(data: Uint8ClampedArray, w: number, h: number): Uint8Array {
  const out = new Uint8Array(w * h);
  for (let i = 0; i < w * h; i++) {
    const r = data[i * 4]!;
    const g = data[i * 4 + 1]!;
    const b = data[i * 4 + 2]!;
    const a = data[i * 4 + 3]! / 255;
    const lum = 0.299 * r + 0.587 * g + 0.114 * b;
    out[i] = Math.round(255 - a * (255 - lum));
  }
  return out;
}

/** しきい値より暗ければ黒（1） */
export function threshold(gray: Uint8Array, t: number): Uint8Array {
  const out = new Uint8Array(gray.length);
  for (let i = 0; i < gray.length; i++) out[i] = gray[i]! < t ? 1 : 0;
  return out;
}

/**
 * Floyd–Steinberg ディザ（写真やグラデーション向け）。
 * `bias` は明るさの補正（+ で暗め・− で明るめ）。
 */
export function dither(gray: Uint8Array, w: number, h: number, bias = 0): Uint8Array {
  const buf = new Float32Array(gray.length);
  for (let i = 0; i < gray.length; i++) buf[i] = gray[i]! - bias;
  const out = new Uint8Array(gray.length);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = y * w + x;
      const old = buf[i]!;
      const v = old < 128 ? 0 : 255;
      out[i] = v === 0 ? 1 : 0;
      const e = old - v;
      if (x + 1 < w) buf[i + 1]! += (e * 7) / 16;
      if (y + 1 < h) {
        if (x > 0) buf[i + w - 1]! += (e * 3) / 16;
        buf[i + w]! += (e * 5) / 16;
        if (x + 1 < w) buf[i + w + 1]! += e / 16;
      }
    }
  }
  return out;
}

/** 0/1 の画素を、1 行 ceil(w/8) バイト・MSB が左に詰める（Rust の Bitmap::pack と同じ） */
export function packBits(bits: Uint8Array, w: number, h: number): number[] {
  const wb = Math.ceil(w / 8);
  const out = new Array<number>(wb * h).fill(0);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      if (bits[y * w + x]) out[y * wb + (x >> 3)]! |= 0x80 >> (x & 7);
    }
  }
  return out;
}

/** QR を枠の中に、整数ドットのモジュールで真ん中に置く。m が 0 なら入らない */
export function qrCells(n: number, boxW: number, boxH: number): { m: number; dx: number; dy: number } {
  const m = Math.floor(Math.min(boxW, boxH) / n);
  const size = n * m;
  return { m, dx: Math.floor((boxW - size) / 2), dy: Math.floor((boxH - size) / 2) };
}

/**
 * 文字が枠に収まる大きさ（ドット）を探す。`measure(line, size)` は 1 行の幅。
 * 収まれば start のまま、だめなら 1 ずつ小さく（最小 6）。
 */
export function fitFontSize(
  lines: string[],
  maxW: number,
  maxH: number,
  start: number,
  lineHeight: number,
  measure: (line: string, size: number) => number,
): number {
  let size = Math.max(6, Math.round(start));
  for (; size > 6; size--) {
    const tall = lines.length * size * lineHeight;
    const wide = Math.max(0, ...lines.map((l) => measure(l, size)));
    if (tall <= maxH + 0.5 && wide <= maxW + 0.5) break;
  }
  return size;
}

/**
 * 動かしている要素の中心がラベルの中心に近ければ吸い付ける。
 * 戻り値の snapped は、ガイド線を出すかどうか。
 */
export function snapCenter(pos: number, size: number, total: number, tol: number): { pos: number; snapped: boolean } {
  const center = Math.round((total - size) / 2);
  if (Math.abs(pos - center) <= tol) return { pos: center, snapped: true };
  return { pos, snapped: false };
}

/** mm ⇔ ドット（203 dpi ≒ 8 ドット/mm） */
export const DOTS_PER_MM = 8;
export const mmToDots = (mm: number) => Math.round(mm * DOTS_PER_MM);
export const dotsToMm = (d: number) => Math.round((d / DOTS_PER_MM) * 100) / 100;
