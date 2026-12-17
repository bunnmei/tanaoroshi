// プロパティ欄の入力部品。値が変わったら描き直して確定する
import { el } from "../dom";
import { changed } from "./edit";
import { commit } from "./history";
import { redraw } from "./stage";

export function field(label: string, input: HTMLElement, hint?: string) {
  return el("label", { class: "field" }, el("span", {}, label), input, ...(hint ? [el("small", {}, hint)] : []));
}

export function num(value: number, onInput: (v: number) => void, opts: { min?: number; max?: number; step?: number } = {}) {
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

export function range(value: number, min: number, max: number, step: number, onInput: (v: number) => void) {
  const i = el("input", { type: "range", min: String(min), max: String(max), step: String(step), value: String(value) });
  i.oninput = () => {
    onInput(parseFloat(i.value));
    changed();
  };
  return i;
}

export function check(label: string, value: boolean, onChange: (v: boolean) => void, rebuild = false) {
  const i = el("input", { type: "checkbox", checked: value });
  i.onchange = () => {
    onChange(i.checked);
    redraw();
    commit(rebuild);
  };
  return el("label", { class: "check" }, i, " " + label);
}

export function dropdown<T extends string>(value: T, options: [T, string][], onChange: (v: T) => void, rebuild = false) {
  const s = el("select", {}, ...options.map(([v, l]) => el("option", { value: v, selected: v === value }, l)));
  s.onchange = () => {
    onChange(s.value as T);
    redraw();
    commit(rebuild);
  };
  return s;
}

export function segmented<T extends string>(value: T, options: [T, string, string][], onChange: (v: T) => void) {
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

export function button(label: string, onClick: () => void, title = "", cls = "") {
  const b = el("button", { type: "button", title, class: cls }, label);
  b.onclick = onClick;
  return b;
}
