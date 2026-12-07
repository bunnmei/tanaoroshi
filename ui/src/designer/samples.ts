// 最初から入っている見本（テンプレートの「見本」と、初めて開いたときのデザイン）
import { FONTS, newId, type Design, type El } from "./model";

const SANS = FONTS[0]!.value;

/** アプリのアイコン（ui/public/icon.svg）を data: URL にする。保存しても消えないように */
let iconSrc: Promise<string> | null = null;
function appIcon(): Promise<string> {
  iconSrc ??= fetch("/icon.svg")
    .then((r) => r.text())
    .then((t) => "data:image/svg+xml;base64," + btoa(unescape(encodeURIComponent(t))))
    .catch(() => "");
  return iconSrc;
}

function text(x: number, y: number, w: number, h: number, t: string, o: Partial<Extract<El, { kind: "text" }>> = {}): El {
  return {
    id: newId(),
    kind: "text",
    x,
    y,
    w,
    h,
    invert: false,
    text: t,
    font: SANS,
    size: 40,
    bold: true,
    align: "left",
    fit: true,
    lineHeight: 1.1,
    threshold: 128,
    ...o,
  };
}

function frame(w: number, stroke = 2, radius = 10): El {
  return { id: newId(), kind: "rect", x: 0, y: 0, w, h: 96, invert: false, fill: false, stroke, radius };
}

export interface Sample {
  key: string;
  name: string;
  make(): Promise<Design>;
}

export const SAMPLES: Sample[] = [
  {
    key: "parts",
    name: "パーツ袋（アイコン・文字・白抜き・QR）",
    async make() {
      const src = await appIcon();
      const els: El[] = [];
      if (src) {
        els.push({
          id: newId(),
          kind: "image",
          x: 4,
          y: 8,
          w: 80,
          h: 80,
          invert: false,
          src,
          name: "icon.svg",
          aspect: 1,
          keepAspect: true,
          mode: "threshold",
          threshold: 160,
        });
      }
      els.push(
        text(92, 6, 132, 50, "抵抗 10kΩ\n0603 1%"),
        text(92, 60, 132, 30, "箱A-3", { invert: true, size: 26, align: "center" }),
        { id: newId(), kind: "qr", x: 232, y: 8, w: 80, h: 80, invert: false, text: "https://example.com/p/12", ec: "M" },
        frame(320),
      );
      return { lenMm: 40, elements: els };
    },
  },
  {
    key: "cable",
    name: "ケーブルの名札（大きな文字＋枠）",
    async make() {
      return {
        lenMm: 30,
        elements: [text(8, 8, 224, 80, "USB-C\n1m 60W", { size: 44, align: "center" }), frame(240, 3, 12)],
      };
    },
  },
  {
    key: "drawer",
    name: "引き出しの見出し（見出し＋線＋小さい文字）",
    async make() {
      return {
        lenMm: 50,
        elements: [
          text(12, 6, 376, 52, "抵抗 E12", { size: 48, align: "center" }),
          { id: newId(), kind: "rect", x: 24, y: 60, w: 352, h: 2, invert: false, fill: true, stroke: 2, radius: 0 },
          text(12, 66, 376, 26, "10Ω〜1MΩ ・ 0603 / 1%", { size: 22, bold: false, align: "center" }),
        ],
      };
    },
  },
];
