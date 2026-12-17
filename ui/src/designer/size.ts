// ラベルの長さ（30 / 40 / 50 mm か、自由な長さ）
import { $ } from "../dom";
import { commit } from "./history";
import { st } from "./state";

export const SIZES = [30, 40, 50];

/** 長さのプルダウンと入力欄を、いまのデザインに合わせる */
export function syncSizeUi() {
  const s = $<HTMLSelectElement>("#d-size");
  const preset = SIZES.includes(st.design.lenMm);
  s.value = preset ? String(st.design.lenMm) : "custom";
  const c = $<HTMLInputElement>("#d-len");
  c.hidden = preset;
  c.value = String(st.design.lenMm);
}

export function setLength(mm: number) {
  if (!Number.isFinite(mm) || mm < 5 || mm > 200) return;
  st.design.lenMm = mm;
  commit();
}

export function initSize() {
  const size = $<HTMLSelectElement>("#d-size");
  size.onchange = () => {
    const custom = size.value === "custom";
    $<HTMLInputElement>("#d-len").hidden = !custom;
    if (!custom) setLength(parseInt(size.value, 10));
    else $<HTMLInputElement>("#d-len").focus();
  };
  $<HTMLInputElement>("#d-len").onchange = (ev) => setLength(parseFloat((ev.target as HTMLInputElement).value));
}
