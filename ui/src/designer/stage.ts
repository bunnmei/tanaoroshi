// ラベルの描画：2 値の画像を倍率に合わせて描き、余白・ガイド・要素の枠・実寸を重ねる
import { $ } from "../dom";
import { dotsToMm } from "./bitmap";
import type { El } from "./model";
import { render, type Rendered } from "./render";
import { sel, st, stage, unprintable } from "./state";

/** 印刷されない端に、要素の黒い部分がかかっていれば警告を足す */
function warnUnprintable(r: Rendered) {
  const { start, end } = unprintable();
  if (!start && !end) return;
  const zones: [number, number, string][] = [];
  if (start) zones.push([0, start, `左端 ${dotsToMm(start)} mm`]);
  if (end) zones.push([r.w - end, r.w, `右端 ${dotsToMm(end)} mm`]);
  for (const e of st.design.elements) {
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

let raf = 0;
/** 次のフレームで描き直す（何度呼んでも 1 回） */
export function redraw() {
  if (raf) return;
  raf = requestAnimationFrame(() => {
    raf = 0;
    draw();
  });
}

const small = document.createElement("canvas");

export function draw() {
  const out = render(st.design);
  st.out = out;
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
  if (st.zoomSetting === "fit") {
    // 幅と高さの両方に収まる整数倍（狭い画面では 1 倍まで下げる）
    const cs = getComputedStyle(wrap);
    const padX = parseFloat(cs.paddingLeft) + parseFloat(cs.paddingRight) + 8;
    const padY = parseFloat(cs.paddingTop) + parseFloat(cs.paddingBottom) + 8;
    const aw = Math.max(W, wrap.clientWidth - padX);
    const ah = Math.max(H, wrap.clientHeight - padY);
    st.zoom = Math.max(1, Math.min(10, Math.floor(Math.min(aw / W, ah / H))));
  } else st.zoom = st.zoomSetting;
  const zoom = st.zoom;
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
  if (st.showMargin) {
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
  if (st.guides.x) line(g, (W / 2) * zoom, 0, (W / 2) * zoom, H * zoom);
  if (st.guides.y) line(g, 0, (H / 2) * zoom, W * zoom, (H / 2) * zoom);
  g.restore();
  // 要素の枠
  for (const e of st.design.elements) {
    const isSel = e.id === st.selected;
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
  a.style.width = `${st.design.lenMm}mm`;
  a.getContext("2d")!.drawImage(small, 0, 0);

  $("#d-size-info").textContent = `${st.design.lenMm} × 12 mm（${W} × ${H} ドット）`;
  showWarning();
}

function line(g: CanvasRenderingContext2D, x0: number, y0: number, x1: number, y1: number) {
  g.beginPath();
  g.moveTo(x0 + 0.5, y0 + 0.5);
  g.lineTo(x1 + 0.5, y1 + 0.5);
  g.stroke();
}

export type Corner = "nw" | "ne" | "sw" | "se";

/** 要素の四隅（画面の px） */
export function corners(e: El): [number, number, Corner][] {
  const zoom = st.zoom;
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

/** 選んでいる要素の警告を出す */
export function showWarning() {
  const box = document.getElementById("d-warning");
  if (!box) return;
  const e = sel();
  const w = e && st.out?.warnings.get(e.id);
  box.hidden = !w;
  box.textContent = w ?? "";
}
