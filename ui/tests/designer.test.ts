import { describe, expect, it } from "vitest";
import { dither, dotsToMm, fitFontSize, grayFromRGBA, mmToDots, packBits, qrCells, snapCenter, threshold } from "../src/designer/bitmap";
import { elementTitle, FONTS, labelWidth, newElement, newImage, sanitize, withOsFallback } from "../src/designer/model";

describe("2 値化", () => {
  it("透明は白、黒は黒", () => {
    const rgba = new Uint8ClampedArray([0, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 128]);
    const g = grayFromRGBA(rgba, 4, 1);
    expect([...g]).toEqual([255, 0, 255, 127]);
    expect([...threshold(g, 128)]).toEqual([0, 1, 0, 1]);
  });

  it("ディザは灰色を半分くらい黒にする", () => {
    const gray = new Uint8Array(100).fill(128);
    const black = dither(gray, 10, 10).reduce((a, b) => a + b, 0);
    expect(black).toBeGreaterThan(35);
    expect(black).toBeLessThan(65);
    expect(dither(new Uint8Array(16).fill(255), 4, 4).every((v) => v === 0)).toBe(true);
    expect(dither(new Uint8Array(16).fill(0), 4, 4).every((v) => v === 1)).toBe(true);
  });
});

describe("詰める", () => {
  it("MSB が左、行ごとに切り上げ", () => {
    const w = 10;
    const bits = new Uint8Array(w * 2);
    bits[0] = 1; // (0,0)
    bits[9] = 1; // (9,0)
    bits[w + 7] = 1; // (7,1)
    expect(packBits(bits, w, 2)).toEqual([0x80, 0x40, 0x01, 0x00]);
  });
});

describe("配置", () => {
  it("QR は整数ドットで真ん中", () => {
    expect(qrCells(25, 80, 80)).toEqual({ m: 3, dx: 2, dy: 2 });
    expect(qrCells(25, 100, 80)).toEqual({ m: 3, dx: 12, dy: 2 });
    expect(qrCells(25, 20, 20).m).toBe(0);
  });

  it("文字は枠に収まるまで縮める", () => {
    const measure = (l: string, s: number) => l.length * s;
    expect(fitFontSize(["ABCD"], 200, 96, 40, 1.1, measure)).toBe(40);
    expect(fitFontSize(["ABCDEFGHIJ"], 200, 96, 40, 1.1, measure)).toBe(20);
    expect(fitFontSize(["A", "B", "C", "D"], 200, 96, 40, 1.1, measure)).toBe(21);
    expect(fitFontSize(["x".repeat(500)], 100, 96, 40, 1.1, measure)).toBe(6);
  });

  it("中心に吸い付く", () => {
    expect(snapCenter(99, 40, 240, 2)).toEqual({ pos: 100, snapped: true });
    expect(snapCenter(90, 40, 240, 2)).toEqual({ pos: 90, snapped: false });
    expect(snapCenter(99, 40, 240, -1).snapped).toBe(false);
  });

  it("mm とドット", () => {
    expect(mmToDots(30)).toBe(240);
    expect(dotsToMm(12)).toBe(1.5);
  });
});

describe("データ", () => {
  it("新しい要素はラベルの中", () => {
    const W = labelWidth({ lenMm: 30, elements: [] });
    expect(W).toBe(240);
    for (const k of ["text", "qr", "rect", "line"] as const) {
      const e = newElement(k, W);
      expect(e.x).toBeGreaterThanOrEqual(0);
      expect(e.x + e.w).toBeLessThanOrEqual(W);
      expect(e.y + e.h).toBeLessThanOrEqual(96);
    }
    expect(elementTitle(newElement("line", W))).toBe("線");
  });

  it("横長の画像は幅に合わせる", () => {
    const img = newImage("data:image/svg+xml;base64,", "logo.svg", 5, 240);
    expect(img.w).toBe(232);
    expect(img.h).toBe(46);
    expect(img.mode).toBe("threshold");
    expect(newImage("data:image/png;base64,", "p.png", 1, 240).mode).toBe("dither");
  });

  it("壊れた保存データは使わない", () => {
    expect(sanitize(null)).toBeNull();
    expect(sanitize({ lenMm: "30" })).toBeNull();
    const d = sanitize({ lenMm: 999, elements: [{ kind: "text", x: 0, y: 0, w: 1, h: 1 }, { kind: "bad" }] });
    expect(d?.lenMm).toBe(200);
    expect(d?.elements).toHaveLength(1);
    expect(d?.elements[0]?.id).toBeTruthy();
  });
});

describe("書体（Noto が無い OS）", () => {
  it("総称の前に OS の日本語書体を足す", () => {
    expect(withOsFallback('"Noto Sans CJK JP", sans-serif')).toBe('"Noto Sans CJK JP", "Hiragino Sans", "Yu Gothic", "Meiryo", sans-serif');
    expect(withOsFallback('"Noto Serif CJK JP", serif')).toBe('"Noto Serif CJK JP", "Hiragino Mincho ProN", "Yu Mincho", serif');
    expect(withOsFallback('"Noto Sans Mono CJK JP", monospace')).toBe('"Noto Sans Mono CJK JP", "Osaka-Mono", "MS Gothic", monospace');
  });
  it("選べる書体はすべて足される・総称が無ければそのまま", () => {
    for (const f of FONTS) expect(withOsFallback(f.value)).not.toBe(f.value);
    expect(withOsFallback('"Foo"')).toBe('"Foo"');
  });
});
