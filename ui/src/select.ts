// プルダウン（<select>）の開いた一覧を HTML で描く。
// 標準の一覧は GTK が描くので、KDE（Breeze）などではアプリのテーマに関係なく OS の色（ダーク）になってしまうため。
// <select> 自体はそのまま使い、値を選んだら input / change を送る（既存の onchange はそのまま動く）。

let cur: { sel: HTMLSelectElement; pop: HTMLDivElement; items: HTMLDivElement[]; active: number } | null = null;

const usable = (sel: HTMLSelectElement) => !sel.multiple && sel.size <= 1 && !sel.disabled;

function close(refocus = false) {
  if (!cur) return;
  const { sel, pop } = cur;
  cur = null;
  pop.remove();
  if (refocus) sel.focus();
}

function choose(i: number) {
  if (!cur) return;
  const { sel, items } = cur;
  const it = items[i];
  if (!it) return;
  const idx = Number(it.dataset.index);
  close(true);
  if (sel.selectedIndex === idx) return;
  sel.selectedIndex = idx;
  sel.dispatchEvent(new Event("input", { bubbles: true }));
  sel.dispatchEvent(new Event("change", { bubbles: true }));
}

function setActive(i: number) {
  if (!cur) return;
  const { items } = cur;
  if (!items.length) return;
  i = Math.max(0, Math.min(items.length - 1, i));
  items[cur.active]?.classList.remove("active");
  cur.active = i;
  const it = items[i]!;
  it.classList.add("active");
  // scrollIntoView は外側（ダイアログ）までスクロールして一覧が閉じてしまうので、一覧の中だけ動かす
  const pop = cur.pop;
  if (it.offsetTop < pop.scrollTop) pop.scrollTop = it.offsetTop;
  else if (it.offsetTop + it.offsetHeight > pop.scrollTop + pop.clientHeight)
    pop.scrollTop = it.offsetTop + it.offsetHeight - pop.clientHeight;
}

function open(sel: HTMLSelectElement) {
  close();
  const pop = document.createElement("div");
  pop.className = "select-pop";
  pop.setAttribute("role", "listbox");
  const items: HTMLDivElement[] = [];
  let active = 0;
  const addOption = (o: HTMLOptionElement, inGroup: boolean) => {
    if (o.hidden) return;
    const d = document.createElement("div");
    d.className = "opt" + (inGroup ? " in-group" : "");
    d.textContent = o.label || o.text;
    if (o.disabled) {
      d.classList.add("disabled");
      pop.append(d);
      return;
    }
    d.dataset.index = String(o.index);
    if (o.index === sel.selectedIndex) {
      d.classList.add("selected");
      active = items.length;
    }
    const n = items.length;
    d.onmousedown = (ev) => ev.preventDefault(); // select からフォーカスを外さない
    d.onclick = () => choose(n);
    d.onmousemove = () => setActive(n);
    items.push(d);
    pop.append(d);
  };
  for (const c of sel.children) {
    if (c instanceof HTMLOptGroupElement) {
      const g = document.createElement("div");
      g.className = "group";
      g.textContent = c.label;
      pop.append(g);
      for (const o of c.children) if (o instanceof HTMLOptionElement) addOption(o, true);
    } else if (c instanceof HTMLOptionElement) addOption(c, false);
  }
  // モーダルの中では、同じダイアログに入れないと後ろに隠れる
  (sel.closest("dialog[open]") ?? document.body).append(pop);

  const r = sel.getBoundingClientRect();
  const below = window.innerHeight - r.bottom - 8;
  const above = r.top - 8;
  pop.style.minWidth = `${r.width}px`;
  pop.style.left = `${Math.max(4, Math.min(r.left, window.innerWidth - pop.offsetWidth - 4))}px`;
  const h = pop.scrollHeight;
  if (h <= below || below >= above) {
    pop.style.top = `${r.bottom + 2}px`;
    pop.style.maxHeight = `${Math.max(80, below)}px`;
  } else {
    pop.style.bottom = `${window.innerHeight - r.top + 2}px`;
    pop.style.maxHeight = `${above}px`;
  }
  cur = { sel, pop, items, active: 0 };
  setActive(active);
}

export function initSelectPopups() {
  document.addEventListener(
    "mousedown",
    (ev) => {
      const t = ev.target as Element;
      if (cur && cur.pop.contains(t)) return;
      const sel = t.closest?.("select");
      if (ev.button !== 0 || !(sel instanceof HTMLSelectElement) || !usable(sel)) {
        close();
        return;
      }
      ev.preventDefault(); // 標準の一覧を出さない
      sel.focus();
      if (cur?.sel === sel) close();
      else open(sel);
    },
    true,
  );
  document.addEventListener(
    "keydown",
    (ev) => {
      if (cur) {
        const k = ev.key;
        const page = 8;
        const map: Record<string, () => void> = {
          ArrowDown: () => setActive(cur!.active + 1),
          ArrowUp: () => setActive(cur!.active - 1),
          PageDown: () => setActive(cur!.active + page),
          PageUp: () => setActive(cur!.active - page),
          Home: () => setActive(0),
          End: () => setActive(cur!.items.length - 1),
          Enter: () => choose(cur!.active),
          " ": () => choose(cur!.active),
          Escape: () => close(true), // ダイアログは閉じない
        };
        if (k === "Tab") return close();
        const f = map[k];
        if (f) {
          ev.preventDefault();
          ev.stopPropagation();
          f();
        }
        return;
      }
      const sel = ev.target;
      if (!(sel instanceof HTMLSelectElement) || !usable(sel)) return;
      if (ev.key === " " || ev.key === "F4" || (ev.altKey && (ev.key === "ArrowDown" || ev.key === "ArrowUp"))) {
        ev.preventDefault();
        open(sel);
      }
    },
    true,
  );
  // 位置がずれるので、スクロール・リサイズ・ウィンドウを離れたら閉じる
  document.addEventListener("scroll", (ev) => {
    if (cur && !cur.pop.contains(ev.target as Node)) close();
  }, true);
  window.addEventListener("resize", () => close());
  window.addEventListener("blur", () => close());
}
