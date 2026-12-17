import type { Preview } from "./api";
import { unpackBits } from "./format";

/** ラベルのプレビュー（1 ドット＝3 px）と、QR の中身を出す */
export function drawPreview(canvas: HTMLCanvasElement, qrText: HTMLElement, pv: Preview) {
  const px = unpackBits(pv.w, pv.h, pv.bits);
  const s = 3; // 拡大
  canvas.width = pv.w * s;
  canvas.height = pv.h * s;
  const ctx = canvas.getContext("2d")!;
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.fillStyle = "#111";
  for (let y = 0; y < pv.h; y++) for (let x = 0; x < pv.w; x++) if (px[y * pv.w + x]) ctx.fillRect(x * s, y * s, s, s);
  qrText.textContent = pv.qr || "（場所の名前が長いので QR なし）";
}
