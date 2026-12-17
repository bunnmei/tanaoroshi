// ラベル作成画面の状態（各モジュールで共有する）
import { $ } from "../dom";
import { emptyDesign, type Design, type El } from "./model";
import type { Rendered } from "./render";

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

export let ctx: Ctx;
export function setCtx(c: Ctx) {
  ctx = c;
}

export const st = {
  design: emptyDesign(30) as Design,
  /** 選んでいる要素の id */
  selected: null as string | null,
  /** 最後に描いた結果 */
  out: null as Rendered | null,
  zoomSetting: "fit" as "fit" | number,
  zoom: 6,
  showMargin: true,
  /** 真ん中に吸い付いたときのガイド */
  guides: { x: false, y: false },
  /** 元に戻す用（デザインの JSON） */
  history: [] as string[],
  hIndex: -1,
  /** ラベル作成画面を表示中 */
  active: false,
};

export const stage = () => $<HTMLCanvasElement>("#d-stage");

/** 選んでいる要素 */
export const sel = (): El | undefined => st.design.elements.find((e) => e.id === st.selected);

/** 印刷されない端の幅（ドット）。印刷位置の調整でずらした分 */
export function unprintable(): { start: number; end: number } {
  const off = ctx?.offsetX() ?? 0;
  return { start: Math.max(0, -off), end: Math.max(0, off) };
}
