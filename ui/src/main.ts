import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { initSelectPopups } from "./select";
import { initTitlebar } from "./titlebar";
import { api, type Category, type Part, type Theme, type PartInput, type PrintProgress, type Settings, type StockLog, type SyncResult, type UsbInfo } from "./api";
import { designerSettingsChanged, initDesigner, showDesigner } from "./designer/view";
import { $, askUnsaved, closeOnBackdrop, el, onTextInput } from "./dom";
import { fillLocationSelect, initLocations, loadLocations, openLocations } from "./locations";
import { drawPreview } from "./preview";
import { categoryOptions, emptyInput, hintsFor, logLabel, parseDelta, signed, usbLabel } from "./format";

const state = {
  parts: [] as Part[],
  selected: new Set<number>(),
  current: null as number | null, // 表示中のパーツ（新規は null）
  settings: null as Settings | null,
  categories: [] as Category[],
  printing: false,
  syncing: false,
  closing: false, // 閉じる途中の同期で食い違いが出た
};

// ---------- 共通 ----------

let toastTimer = 0;
function toast(msg: string, isError = false) {
  const t = $("#toast");
  t.textContent = msg;
  t.classList.toggle("error", isError);
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (t.hidden = true), isError ? 6000 : 2500);
}

async function run<T>(f: () => Promise<T>): Promise<T | undefined> {
  try {
    return await f();
  } catch (e) {
    toast(String(e), true);
    return undefined;
  }
}

// ---------- 一覧 ----------

async function refreshList() {
  const q = $<HTMLInputElement>("#search").value;
  const arch = $<HTMLInputElement>("#show-archived").checked;
  const parts = await run(() => api.list(q, arch));
  if (!parts) return;
  state.parts = parts;
  const ids = new Set(parts.map((p) => p.id));
  for (const id of [...state.selected]) if (!ids.has(id)) state.selected.delete(id);
  renderList();
}

function renderList() {
  const tb = $("#parts tbody");
  tb.replaceChildren(
    ...state.parts.map((p) => {
      const cb = el("input", { type: "checkbox", checked: state.selected.has(p.id) });
      cb.onclick = (ev) => {
        ev.stopPropagation();
        if (cb.checked) state.selected.add(p.id);
        else state.selected.delete(p.id);
        updateSelectionUi();
      };
      const low = p.min_qty > 0 && p.qty < p.min_qty;
      const tr = el(
        "tr",
        { class: [p.id === state.current ? "current" : "", p.archived ? "archived" : ""].join(" "), dataset: { id: String(p.id) } },
        el("td", {}, cb),
        el("td", { class: "id" }, String(p.id)),
        el("td", { class: "cat", title: categoryTitle(p.category) }, p.category),
        el("td", {}, p.name),
        el("td", {}, p.value),
        el("td", {}, p.package),
        el("td", {}, p.location),
        el("td", { class: "n" + (low ? " low" : "") }, String(p.qty)),
      );
      tr.onclick = () => {
        // 文字をドラッグで選んだときは開かない（選択を残す）
        const sel = window.getSelection();
        if (sel && !sel.isCollapsed && sel.toString().trim() && tr.contains(sel.anchorNode)) return;
        void openPart(p.id);
      };
      return tr;
    }),
  );
  $("#count").textContent = `${state.parts.length} 件`;
  updateSelectionUi();
}

/** いま開いている行の印だけ付け替える（一覧を描き直すと文字の選択が消えるため） */
function markCurrent() {
  for (const tr of document.querySelectorAll<HTMLTableRowElement>("#parts tbody tr")) {
    tr.classList.toggle("current", tr.dataset.id === String(state.current));
  }
}

function categoryTitle(code: string): string {
  return state.categories.find((c) => c.code === code)?.name ?? "";
}

function updateSelectionUi() {
  const n = state.selected.size;
  const b = $<HTMLButtonElement>("#print-selected");
  b.disabled = n === 0 || state.printing;
  b.textContent = n ? `選択を印刷（${n} 枚）` : "選択を印刷";
  const all = $<HTMLInputElement>("#select-all");
  all.checked = n > 0 && n === state.parts.length;
  all.indeterminate = n > 0 && n < state.parts.length;
}

// ---------- 詳細・編集 ----------

const FIELDS: { key: keyof PartInput; label: string; type?: string; list?: string; wide?: boolean }[] = [
  { key: "name", label: "名前 *", wide: true },
  { key: "category", label: "分類" },
  { key: "value", label: "値" },
  { key: "package", label: "パッケージ", list: "dl-package" },
  { key: "location", label: "保管場所" },
  { key: "qty", label: "数量", type: "number" },
  { key: "min_qty", label: "最低数量", type: "number" },
  { key: "datasheet_url", label: "データシート URL", wide: true },
];

function readForm(form: HTMLFormElement): PartInput {
  const fd = new FormData(form);
  const v = (k: string) => String(fd.get(k) ?? "");
  return {
    name: v("name"),
    category: v("category"),
    value: v("value"),
    package: v("package"),
    location: v("location"),
    qty: Math.max(0, parseInt(v("qty") || "0", 10) || 0),
    min_qty: Math.max(0, parseInt(v("min_qty") || "0", 10) || 0),
    datasheet_url: v("datasheet_url"),
    notes: v("notes"),
  };
}

function renderForm(input: PartInput, part: Part | null): HTMLFormElement {
  const form = el("form", { class: "part-form" });
  for (const f of FIELDS) {
    if (f.key === "category") {
      const sel = el("select", { name: "category" });
      for (const o of categoryOptions(state.categories, input.category)) sel.append(el("option", { value: o.value }, o.label));
      sel.value = input.category;
      sel.onchange = () => applyHints(form, sel.value);
      form.append(el("label", {}, f.label, sel));
      continue;
    }
    if (f.key === "location") {
      const sel = el("select", { name: "location", class: "loc-select" });
      fillLocationSelect(sel, input.location);
      const edit = el("button", { type: "button", title: "場所の一覧を追加・編集" }, "編集");
      edit.onclick = () => openLocations();
      form.append(el("label", {}, f.label, el("div", { class: "loc-row" }, sel, edit)));
      continue;
    }
    const inp = el("input", { name: f.key, value: String(input[f.key]), type: f.type ?? "text" });
    if (f.type === "number") inp.min = "0";
    if (f.list) inp.setAttribute("list", f.list);
    if (f.key === "name") inp.required = true;
    form.append(el("label", { class: f.wide ? "wide" : "" }, f.label, inp));
  }
  const notes = el("textarea", { name: "notes", value: input.notes, rows: 5, class: "notes", placeholder: "用途・購入先・注意など" });
  notes.oninput = () => growTextarea(notes);
  form.append(el("label", { class: "wide" }, "メモ", notes));
  // 画面に入ってから高さを合わせる（入る前は scrollHeight が 0）
  requestAnimationFrame(() => growTextarea(notes));
  const actions = el("div", { class: "actions wide" });
  const save = el("button", { type: "submit", class: "primary" }, part ? "保存" : "登録");
  actions.append(save);
  if (part) {
    const arch = el("button", { type: "button" }, part.archived ? "アーカイブから戻す" : "アーカイブ");
    arch.onclick = async () => {
      const p = await run(() => api.archive(part.id, !part.archived));
      if (p) {
        toast(p.archived ? `#${p.id} をアーカイブしました（一覧から隠す。消してはいません）` : `#${p.id} を戻しました`);
        await refreshList();
        await openPart(p.id);
      }
    };
    actions.append(arch);
  }
  form.append(actions);
  applyHints(form, input.category);
  form.onsubmit = async (ev) => {
    ev.preventDefault();
    const data = readForm(form);
    const p = await run(() => (part ? api.update(part.id, data) : api.create(data)));
    if (!p) return;
    toast(part ? `#${p.id} を保存しました` : `#${p.id} を登録しました`);
    await refreshList();
    await refreshSuggestions();
    await openPart(p.id);
  };
  return form;
}

/** 書いた分だけ高くする（最低は rows の分。上限を超えたらスクロール） */
function growTextarea(t: HTMLTextAreaElement) {
  t.style.height = "auto";
  t.style.height = `${t.scrollHeight + 2}px`;
}

function applyHints(form: HTMLFormElement, code: string) {
  const h = hintsFor(state.categories, code);
  (form.elements.namedItem("value") as HTMLInputElement).placeholder = h.value;
  (form.elements.namedItem("package") as HTMLInputElement).placeholder = h.package;
}

function renderStock(part: Part): HTMLElement {
  const box = el("div", { class: "stock" });
  const low = part.min_qty > 0 && part.qty < part.min_qty;
  box.append(
    el("div", { class: "qty" + (low ? " low" : "") }, String(part.qty)),
    el("div", { class: "min" }, part.min_qty > 0 ? `最低 ${part.min_qty}` : ""),
  );
  const reason = el("input", { placeholder: "理由（任意）" });
  const amount = el("input", { placeholder: "±数（例 -5）", size: 8 });
  const btns = el("div", { class: "btns" });
  for (const d of [-10, -1, 1, 10]) {
    const b = el("button", { type: "button", class: d < 0 ? "minus" : "plus" }, signed(d));
    b.onclick = () => adjust(part.id, d, reason.value);
    btns.append(b);
  }
  const apply = el("button", { type: "button" }, "反映");
  const doApply = () => {
    const d = parseDelta(amount.value);
    if (d === null) return toast("±の数を入れてください（例 -5、+20）", true);
    void adjust(part.id, d, reason.value);
  };
  apply.onclick = doApply;
  amount.onkeydown = (e) => {
    if (e.key === "Enter") doApply();
  };
  box.append(btns, el("div", { class: "row" }, amount, reason, apply));
  return box;
}

async function adjust(id: number, delta: number, reason: string) {
  const p = await run(() => api.adjust(id, delta, reason));
  if (!p) return;
  toast(`#${id} ${signed(delta)} → ${p.qty}`);
  await refreshList();
  await openPart(id);
}

function renderLogs(logs: StockLog[]): HTMLElement {
  const t = el("table", { class: "logs" });
  for (const l of logs) {
    t.append(
      el(
        "tr",
        {},
        el("td", {}, l.at.slice(5, 16)),
        el("td", {}, logLabel(l)),
        el("td", { class: "n" + (l.delta < 0 ? " minus" : " plus") }, signed(l.delta)),
        el("td", { class: "n" }, `→ ${l.qty_after}`),
      ),
    );
  }
  return t;
}

async function renderPreview(canvas: HTMLCanvasElement, qrText: HTMLElement, id: number) {
  const pv = await run(() => api.preview(id));
  if (pv) drawPreview(canvas, qrText, pv);
}

function renderLabelBox(part: Part): HTMLElement {
  const canvas = el("canvas", { class: "preview" });
  const qr = el("code", { class: "qr" });
  const copies = el("input", { type: "number", min: "1", max: "20", value: "1", size: 3 });
  const print = el("button", { type: "button", class: "primary" }, "ラベルを印刷");
  print.onclick = () => printIds([part.id], Math.max(1, parseInt(copies.value, 10) || 1));
  const box = el(
    "div",
    { class: "label-box" },
    canvas,
    el("div", { class: "row" }, qr),
    el("div", { class: "row" }, "枚数", copies, print),
  );
  void renderPreview(canvas, qr, part.id);
  return box;
}

async function openPart(id: number | null) {
  state.current = id;
  const pane = $("#detail");
  if (id === null) {
    pane.replaceChildren(el("h2", {}, "新規登録"), renderForm(emptyInput(), null));
    $<HTMLInputElement>("input[name=name]", pane).focus();
    markCurrent();
    return;
  }
  const d = await run(() => api.get(id));
  if (!d) return;
  const p = d.part;
  const title = el("h2", {}, el("span", { class: "id" }, `#${p.id} `), p.name, p.archived ? el("span", { class: "tag" }, "アーカイブ") : "");
  const ds = p.datasheet_url
    ? el("a", { href: p.datasheet_url, target: "_blank", rel: "noopener" }, "データシート")
    : "";
  pane.replaceChildren(
    title,
    // 在庫とラベルは横に並べ（狭ければ縦）、編集フォーム（メモ）は幅いっぱいに
    el("div", { class: "cols" }, renderStock(p), renderLabelBox(p)),
    renderForm(p, p),
    ds ? el("p", { class: "ds" }, ds) : "",
    el("h3", {}, "記録"),
    renderLogs(d.logs),
  );
  markCurrent();
}

// ---------- 印刷 ----------

/** 印刷中の表示をして f を実行する（二重に印刷しない）。ほかの印刷中なら何もせず undefined */
async function printing<T>(text: string, f: () => Promise<T>): Promise<T | undefined> {
  if (state.printing) return undefined;
  state.printing = true;
  updateSelectionUi();
  setPrinter("busy", text);
  try {
    return await run(f);
  } finally {
    state.printing = false;
    updateSelectionUi();
    await refreshPrinter();
  }
}

async function printIds(ids: number[], copies = 1) {
  const n = await printing(`印刷中… 0/${ids.length}`, () => api.print(ids, copies));
  if (n !== undefined) toast(`${n} 種類 × ${copies} 枚を印刷しました`);
}

// ---------- プリンタ ----------

function setPrinter(kind: "off" | "on" | "busy" | "warn", text: string) {
  $("#printer-dot").className = "dot " + kind;
  $("#printer-text").textContent = text;
}

async function refreshPrinter() {
  const s = await run(() => api.printerStatus());
  showPrinter(s);
}

function showPrinter(s: Awaited<ReturnType<typeof api.printerStatus>> | undefined) {
  const on = !!s?.connected;
  $("#printer-connect").hidden = on;
  $("#printer-disconnect").hidden = !on;
  if (!s || !on) return setPrinter("off", "プリンタ未接続");
  const parts = [s.name || "Q30"];
  if (s.battery !== null) parts.push(`電池 ${s.battery}%`);
  if (s.paper_ok === false) parts.push("用紙なし");
  setPrinter(s.paper_ok === false ? "warn" : "on", parts.join(" · "));
}

// ---------- 設定 ----------

function applyTheme(t: Theme) {
  document.documentElement.dataset.theme = t;
  localStorage.setItem("theme", t);
  // プルダウンの開いた一覧などは GTK が描くので、ウィンドウのテーマも合わせる（null はシステムに合わせる）
  void getCurrentWindow()
    .setTheme(t === "system" ? null : t)
    .catch(() => {});
}

async function refreshSuggestions() {
  const s = await run(() => api.suggestions());
  if (!s) return;
  const fill = (id: string, xs: string[]) => $(id).replaceChildren(...xs.map((v) => el("option", { value: v })));
  fill("#dl-package", s.packages);
}

async function refreshServer() {
  const [info, s] = await Promise.all([api.serverInfo(), api.settingsGet()]);
  state.settings = s;
  designerSettingsChanged();
  applyTheme(s.theme);
  const url = $("#server-url");
  if (info.error) {
    url.textContent = `起動できません: ${info.error}`;
    url.classList.add("error");
  } else {
    url.textContent = `http://${s.lan_ip}:${info.port || s.port}/`;
    url.classList.remove("error");
  }
}

function showUsb(u: UsbInfo) {
  const s = $("#usb-status");
  const l = usbLabel(u);
  s.hidden = !l.text;
  s.textContent = l.text;
  s.title = l.title;
  s.className = "usb " + l.cls;
}

/** スマホで QR を読んだ：在庫の画面に切り替えて、クリックしたときと同じように詳細を出す */
async function showFromPhone(id: number) {
  if ($("#view-parts").hidden) showView("parts");
  await openPart(id);
  document.querySelector("#parts tbody tr.current")?.scrollIntoView({ block: "nearest" });
  toast(`スマホで #${id} を読みました`);
}

function openSettings() {
  const s = state.settings;
  if (!s) return;
  const dlg = $<HTMLDialogElement>("#settings");
  const f = $<HTMLFormElement>("#settings-form");
  (f.elements.namedItem("base_url") as HTMLInputElement).value = s.base_url;
  (f.elements.namedItem("label_size") as HTMLSelectElement).value = s.label_size;
  (f.elements.namedItem("port") as HTMLInputElement).value = String(s.port);
  (f.elements.namedItem("printer_addr") as HTMLInputElement).value = s.printer_addr;
  (f.elements.namedItem("theme") as HTMLSelectElement).value = s.theme;
  (f.elements.namedItem("sync_url") as HTMLInputElement).value = s.sync_url;
  (f.elements.namedItem("offset_x") as HTMLInputElement).value = String(s.offset_x / 8);
  (f.elements.namedItem("offset_y") as HTMLInputElement).value = String(s.offset_y / 8);
  $("#lan-ip").textContent = s.lan_ip;
  void api.dataDir().then((d) => ($("#data-dir").textContent = d));
  settingsSnapshot = JSON.stringify(settingsFromForm());
  dlg.returnValue = "";
  dlg.showModal();
}

/** 開いたとき（または確認用の印刷で保存したとき）の設定画面の中身。変更があるかの判定に使う */
let settingsSnapshot = "";

/** マスクのクリックや Esc で閉じるとき：変更があれば保存するか聞く */
async function requestCloseSettings() {
  const dlg = $<HTMLDialogElement>("#settings");
  if (JSON.stringify(settingsFromForm()) === settingsSnapshot) return dlg.close("cancel");
  const a = await askUnsaved();
  if (a === "save") {
    if ($<HTMLFormElement>("#settings-form").reportValidity()) dlg.close("save");
  } else if (a === "discard") dlg.close("cancel");
}

/** 設定画面の入力から Settings を作る */
function settingsFromForm(): Settings {
  const fd = new FormData($<HTMLFormElement>("#settings-form"));
  const dots = (k: string) => Math.round((parseFloat(String(fd.get(k) ?? "0")) || 0) * 8);
  return {
      base_url: String(fd.get("base_url") ?? ""),
      label_size: String(fd.get("label_size") ?? "12x30"),
      port: parseInt(String(fd.get("port") ?? "8080"), 10) || 8080,
      printer_addr: String(fd.get("printer_addr") ?? ""),
      lan_ip: "",
      theme: String(fd.get("theme") ?? "system") as Theme,
      sync_url: String(fd.get("sync_url") ?? ""),
      offset_x: dots("offset_x"),
      offset_y: dots("offset_y"),
  };
}

async function saveSettings() {
  const s = await run(() => api.settingsSet(settingsFromForm()));
  if (s) {
    const urlChanged = s.sync_url !== state.settings?.sync_url;
    state.settings = s;
    designerSettingsChanged();
    applyTheme(s.theme);
    toast("設定を保存しました");
    await refreshServer();
    if (state.current !== null) await openPart(state.current);
    if (urlChanged && s.sync_url) await syncNow();
  }
}

// ---------- 同期 ----------

function showSyncButton() {
  const b = $<HTMLButtonElement>("#sync");
  b.hidden = !state.settings?.sync_url;
  b.disabled = state.syncing;
  b.textContent = state.syncing ? "同期中…" : "同期";
}

async function afterSync(r: SyncResult | undefined, quiet = false) {
  if (!r) return;
  if (r.kind === "conflict") {
    $("#conflict-local").textContent = String(r.local_parts);
    $("#conflict-remote").textContent = String(r.remote_parts);
    const dlg = $<HTMLDialogElement>("#conflict");
    if (!dlg.open) dlg.showModal();
    return;
  }
  if (r.kind === "push_failed") toast(r.message, true);
  else if (!quiet || r.kind === "pulled") toast(r.message);
}

async function syncNow(quiet = false) {
  if (state.syncing || !state.settings?.sync_url) return;
  state.syncing = true;
  showSyncButton();
  try {
    await afterSync(await run(() => api.syncNow()), quiet);
  } finally {
    state.syncing = false;
    showSyncButton();
  }
}

async function resolveConflict(keep: "local" | "remote") {
  state.syncing = true;
  showSyncButton();
  try {
    const r = await run(() => api.syncResolve(keep));
    await afterSync(r);
    // 閉じる途中だったら、片付いたので閉じる
    if (r && state.closing && r.kind !== "conflict") await api.quit();
  } finally {
    state.syncing = false;
    showSyncButton();
  }
}

// ---------- 画面の切り替え ----------

function showView(name: string) {
  for (const b of document.querySelectorAll<HTMLButtonElement>("header .tabs button")) {
    b.classList.toggle("on", b.dataset.view === name);
  }
  $("#view-parts").hidden = name !== "parts";
  $("#view-designer").hidden = name !== "designer";
  showDesigner(name === "designer");
  localStorage.setItem("view", name);
}

// ---------- 起動 ----------

function wire() {
  for (const b of document.querySelectorAll<HTMLButtonElement>("header .tabs button")) {
    b.onclick = () => showView(b.dataset.view ?? "parts");
  }
  let t = 0;
  // 日本語の変換中は検索しない（確定したら検索）
  onTextInput($<HTMLInputElement>("#search"), () => {
    clearTimeout(t);
    t = window.setTimeout(refreshList, 200);
  });
  $("#show-archived").onchange = refreshList;
  $("#new-part").onclick = () => openPart(null);
  $<HTMLInputElement>("#select-all").onchange = (e) => {
    const on = (e.target as HTMLInputElement).checked;
    state.selected = new Set(on ? state.parts.map((p) => p.id) : []);
    renderList();
  };
  $("#print-selected").onclick = () => printIds([...state.selected].sort((a, b) => a - b));
  $("#printer-connect").onclick = async () => {
    setPrinter("busy", "接続中…（10 秒ほど）");
    const s = await run(() => api.printerConnect());
    showPrinter(s);
  };
  $("#printer-disconnect").onclick = async () => {
    await run(() => api.printerDisconnect());
    showPrinter(undefined);
  };
  $("#open-settings").onclick = openSettings;
  $("#d-offset").onclick = () => {
    openSettings();
    document.querySelector("#settings fieldset.offset")?.scrollIntoView({ block: "center" });
  };
  $("#print-calibration").onclick = async () => {
    // いま入れている調整で印刷する（設定も保存）
    const s = await run(() => api.settingsSet(settingsFromForm()));
    if (!s) return;
    state.settings = s;
    settingsSnapshot = JSON.stringify(settingsFromForm());
    designerSettingsChanged();
    if (state.printing) return;
    state.printing = true;
    setPrinter("busy", "確認用を印刷中…");
    const n = await run(() => api.printCalibration());
    state.printing = false;
    if (n !== undefined) toast("確認用を印刷しました（調整は保存済み）");
    await refreshPrinter();
  };
  $("#sync").onclick = () => syncNow();
  $<HTMLDialogElement>("#conflict").onclose = () => {
    const v = $<HTMLDialogElement>("#conflict").returnValue;
    if (v === "local" || v === "remote") void resolveConflict(v);
    else state.closing = false;
  };
  closeOnBackdrop($<HTMLDialogElement>("#settings"), () => void requestCloseSettings());
  closeOnBackdrop($<HTMLDialogElement>("#unsaved"));
  closeOnBackdrop($<HTMLDialogElement>("#locations"));
  closeOnBackdrop($<HTMLDialogElement>("#conflict"));
  $<HTMLDialogElement>("#settings").onclose = () => {
    if ($<HTMLDialogElement>("#settings").returnValue === "save") void saveSettings();
  };
  document.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key === "f" && !$("#view-parts").hidden) {
      e.preventDefault();
      $<HTMLInputElement>("#search").focus();
    }
  });
}

async function main() {
  initSelectPopups();
  initTitlebar();
  wire();
  await listen<number>("part-changed", async (ev) => {
    toast(`スマホで #${ev.payload} が変わりました`);
    // 場所の変更で一覧に場所が足されることがある
    await loadLocations();
    await refreshList();
    if (state.current === ev.payload) await openPart(ev.payload);
  });
  await listen<PrintProgress>("print-progress", (ev) => {
    const p = ev.payload;
    const pct = Math.round((p.sent / p.bytes) * 100);
    setPrinter("busy", p.id > 0 ? `印刷中… ${p.index + 1}/${p.total}（#${p.id} ${pct}%）` : `印刷中… ${pct}%`);
  });
  await listen<string>("server-error", () => refreshServer());
  await listen<number>("part-show", (ev) => void showFromPhone(ev.payload));
  await listen<UsbInfo>("usb-changed", (ev) => showUsb(ev.payload));
  await listen("data-replaced", async () => {
    await loadLocations();
    await Promise.all([refreshList(), refreshSuggestions()]);
    const cur = state.current;
    if (cur !== null) {
      if (state.parts.some((p) => p.id === cur)) await openPart(cur);
      else $("#detail").replaceChildren(el("p", { class: "empty" }, "このパーツは同期で無くなりました。"));
    }
  });
  await listen("sync-closing", () => {
    state.syncing = true;
    showSyncButton();
    toast("同期してから閉じます…");
  });
  await listen<SyncResult>("sync-conflict", (ev) => {
    state.syncing = false;
    state.closing = true;
    showSyncButton();
    void afterSync(ev.payload);
  });
  await listen("sync-busy", () => toast("同期が終わってから、もう一度閉じてください", true));
  initLocations({ toast, run, print: printing, refreshList });
  initDesigner({
    toast,
    run,
    print: printing,
    offsetX: () => state.settings?.offset_x ?? 0,
    defaultLenMm: () => parseInt(state.settings?.label_size.split("x")[1] ?? "30", 10) || 30,
  });
  showView(localStorage.getItem("view") === "designer" ? "designer" : "parts");
  state.categories = (await run(() => api.categories())) ?? [];
  await loadLocations();
  await Promise.all([refreshList(), refreshSuggestions(), refreshServer()]);
  const usb = await run(() => api.usbInfo());
  if (usb) showUsb(usb);
  showSyncButton();
  await syncNow(true); // 起動時に最新を取得
}

void main();
