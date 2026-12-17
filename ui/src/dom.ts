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

/**
 * モーダルの外側（マスク）をクリックするか Esc で閉じる。
 * requestClose を渡すと、閉じる代わりにそれを呼ぶ（変更があれば確認する、など）。
 * 中でドラッグを始めて外で離したときは閉じない（文字選択のつもりのことが多い）。
 */
export function closeOnBackdrop(dlg: HTMLDialogElement, requestClose: () => void = () => dlg.close("")) {
  // 既定の閉じ方は returnValue を "" にする（前回の値が残ると、その選択をしたことになるため）
  const outside = (ev: MouseEvent) => {
    if (ev.target !== dlg) return false;
    const r = dlg.getBoundingClientRect();
    return ev.clientX < r.left || ev.clientX > r.right || ev.clientY < r.top || ev.clientY > r.bottom;
  };
  let downOutside = false;
  dlg.addEventListener("mousedown", (ev) => (downOutside = outside(ev)));
  dlg.addEventListener("click", (ev) => {
    if (downOutside && outside(ev)) requestClose();
    downOutside = false;
  });
  dlg.addEventListener("cancel", (ev) => {
    ev.preventDefault();
    requestClose();
  });
}

/** 変更を保存するか聞く。"save" / "discard"（保存しない）/ "back"（編集に戻る） */
export function askUnsaved(): Promise<"save" | "discard" | "back"> {
  const dlg = $<HTMLDialogElement>("#unsaved");
  dlg.returnValue = "";
  dlg.showModal();
  return new Promise((resolve) => {
    dlg.addEventListener(
      "close",
      () => {
        const v = dlg.returnValue;
        resolve(v === "save" || v === "discard" ? v : "back");
      },
      { once: true },
    );
  });
}
