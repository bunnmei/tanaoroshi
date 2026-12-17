// キー操作・貼り付け・ドロップ
import { $ } from "../dom";
import { add, addImageFile, changed, duplicate, remove, select } from "./edit";
import { redo, undo } from "./history";
import { labelWidth, newElement, type El } from "./model";
import { updateGeometryInputs } from "./props";
import { sel, st } from "./state";

function typing(t: EventTarget | null) {
  return t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement;
}

function onKey(ev: KeyboardEvent) {
  if (!st.active || typing(ev.target) || document.querySelector("dialog[open]")) return;
  const mod = ev.ctrlKey || ev.metaKey;
  if (mod && ev.key.toLowerCase() === "z") {
    ev.preventDefault();
    if (ev.shiftKey) redo();
    else undo();
    return;
  }
  if (mod && ev.key.toLowerCase() === "y") {
    ev.preventDefault();
    redo();
    return;
  }
  const e = sel();
  if (!e) return;
  if (mod && ev.key.toLowerCase() === "d") {
    ev.preventDefault();
    duplicate();
    return;
  }
  if (ev.key === "Delete" || ev.key === "Backspace") {
    ev.preventDefault();
    remove();
    return;
  }
  if (ev.key === "Escape") {
    select(null);
    return;
  }
  const step = ev.shiftKey ? 8 : 1;
  const d: Record<string, [number, number]> = {
    ArrowLeft: [-step, 0],
    ArrowRight: [step, 0],
    ArrowUp: [0, -step],
    ArrowDown: [0, step],
  };
  const m = d[ev.key];
  if (m) {
    ev.preventDefault();
    e.x += m[0];
    e.y += m[1];
    updateGeometryInputs();
    changed();
  }
}

function onPaste(ev: ClipboardEvent) {
  if (!st.active || typing(ev.target)) return;
  const items = ev.clipboardData?.items;
  if (!items) return;
  for (const it of items) {
    if (it.kind === "file") {
      const f = it.getAsFile();
      if (f && f.type.startsWith("image/")) {
        ev.preventDefault();
        void addImageFile(f);
        return;
      }
    }
  }
  const text = ev.clipboardData?.getData("text/plain")?.trim();
  if (text) {
    ev.preventDefault();
    const W = labelWidth(st.design);
    if (/^https?:\/\//i.test(text) && !text.includes("\n")) {
      add({ ...(newElement("qr", W) as Extract<El, { kind: "qr" }>), text });
    } else {
      const t = newElement("text", W) as Extract<El, { kind: "text" }>;
      add({ ...t, text });
    }
  }
}

export function initKeys() {
  // 画像ファイルのドロップ
  const wrap = $("#d-stage-wrap");
  wrap.addEventListener("dragover", (ev) => {
    ev.preventDefault();
    wrap.classList.add("drop");
  });
  wrap.addEventListener("dragleave", () => wrap.classList.remove("drop"));
  wrap.addEventListener("drop", (ev) => {
    ev.preventDefault();
    wrap.classList.remove("drop");
    for (const f of ev.dataTransfer?.files ?? []) void addImageFile(f);
  });
  document.addEventListener("keydown", onKey);
  document.addEventListener("paste", onPaste);
}
