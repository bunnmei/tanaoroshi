// 画面づくりの小さな道具（在庫画面とラベル作成画面で共有）

export const $ = <T extends HTMLElement = HTMLElement>(sel: string, root: ParentNode = document) =>
  root.querySelector(sel) as T;

export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Partial<HTMLElementTagNameMap[K]> & { class?: string; dataset?: Record<string, string> } = {},
  ...children: (Node | string)[]
): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  const { class: cls, dataset, ...rest } = props;
  if (cls) e.className = cls;
  if (dataset) Object.assign(e.dataset, dataset);
  Object.assign(e, rest);
  e.append(...children);
  return e;
}

/**
 * 文字の入力欄。日本語の変換中（未確定）は何もせず、確定したときに apply する。
 * 変換中に画面を描き直すと、変換中の文字が乱れることがあるため。
 */
export function onTextInput(input: HTMLInputElement | HTMLTextAreaElement, apply: () => void) {
  let composing = false;
  input.addEventListener("compositionstart", () => (composing = true));
  input.addEventListener("compositionend", () => {
    composing = false;
    apply();
  });
  input.addEventListener("input", (ev) => {
    if (composing || (ev as InputEvent).isComposing) return;
    apply();
  });
}
