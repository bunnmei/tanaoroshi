// 保管場所の一覧：パーツの登録・編集のプルダウンと、一覧の追加・名前変更・並べ替え・外す・ラベル印刷
import { api, type Location } from "./api";
import { $, el } from "./dom";
import { drawPreview } from "./preview";

/** main.ts から渡してもらう共通の部品 */
export interface LocationsCtx {
  toast(msg: string, isError?: boolean): void;
  run<T>(f: () => Promise<T>): Promise<T | undefined>;
  /** 印刷中の表示をして f を実行する。ほかの印刷中なら何もせず undefined */
  print<T>(text: string, f: () => Promise<T>): Promise<T | undefined>;
  /** パーツの一覧を読み直す（名前変更でパーツの場所が変わったとき） */
  refreshList(): Promise<void>;
}

let ctx: LocationsCtx;
/** 場所のラベルの長さ（mm）。長いほど文字が大きい。パーツのラベルとは別に覚える */
const LEN_KEY = "location.labelLen";
const lenMm = () => parseInt($<HTMLSelectElement>("#loc-len").value, 10) || 40;
let locations: Location[] = [];

const MANAGE = "__manage__";

/** 保管場所のプルダウンを作る。一覧にない値（古いデータ）もそのまま選べるように残す */
export function fillLocationSelect(sel: HTMLSelectElement, current: string) {
  const names = locations.map((l) => l.name);
  const opts: HTMLOptionElement[] = [el("option", { value: "" }, "（未設定）")];
  for (const n of names) opts.push(el("option", { value: n }, n));
  if (current && !names.includes(current)) opts.push(el("option", { value: current }, `${current}（一覧にない）`));
  opts.push(el("option", { value: MANAGE }, "＋ 場所を追加・編集…"));
  sel.replaceChildren(...opts);
  sel.value = current;
  sel.dataset.prev = current;
  sel.onchange = () => {
    if (sel.value === MANAGE) {
      sel.value = sel.dataset.prev ?? "";
      openLocations(sel);
      return;
    }
    sel.dataset.prev = sel.value;
  };
}

/** 開いているフォームのプルダウンを作り直す（rename は 変更前→変更後） */
function refreshLocationSelects(rename?: [string, string]) {
  for (const sel of document.querySelectorAll<HTMLSelectElement>("select.loc-select")) {
    let cur = sel.dataset.prev ?? sel.value;
    if (rename && cur === rename[0]) cur = rename[1];
    fillLocationSelect(sel, cur);
  }
}

export async function loadLocations() {
  locations = (await ctx.run(() => api.locations())) ?? locations;
  refreshLocationSelects();
}

/** 追加した場所を、このプルダウンで選ぶ（プルダウンの「＋」から開いたとき） */
let locTarget: HTMLSelectElement | null = null;
let locConfirm: string | null = null; // 「外す」を 2 回押しで確定するため
let locLabel: string | null = null; // ラベルを表示している場所

async function showLocationLabel(name: string | null) {
  locLabel = name;
  const box = $("#loc-label");
  box.hidden = !name;
  if (!name) return;
  const pv = await ctx.run(() => api.locationPreview(name, lenMm()));
  if (pv && locLabel === name) drawPreview($<HTMLCanvasElement>("#loc-canvas"), $("#loc-qr"), pv);
}

async function printLocation() {
  const name = locLabel;
  if (!name) return;
  const copies = Math.max(1, parseInt($<HTMLInputElement>("#loc-copies").value, 10) || 1);
  const n = await ctx.print("印刷中…", () => api.printLocations([name], copies, lenMm()));
  if (n !== undefined) ctx.toast(`「${name}」のラベルを ${copies} 枚印刷しました`);
}

export function openLocations(target: HTMLSelectElement | null = null) {
  locTarget = target;
  locConfirm = null;
  void showLocationLabel(null);
  renderLocations();
  $<HTMLDialogElement>("#locations").showModal();
  $<HTMLInputElement>("#loc-new").focus();
}

function renderLocations() {
  const list = $("#loc-list");
  const ls = locations;
  if (!ls.length) {
    list.replaceChildren(el("li", { class: "empty" }, "まだありません。下で追加します。"));
    return;
  }
  list.replaceChildren(
    ...ls.map((l, i) => {
      const name = el("input", { value: l.name, title: "名前を変える（Enter で確定）" });
      const commitRename = async () => {
        const v = name.value.trim();
        if (!v || v === l.name) {
          name.value = l.name;
          return;
        }
        const n = await ctx.run(() => api.locationRename(l.name, v));
        if (n === undefined) {
          name.value = l.name;
          return;
        }
        ctx.toast(n ? `「${l.name}」→「${v}」（パーツ ${n} 件も変更）` : `「${l.name}」→「${v}」`);
        if (locLabel === l.name) void showLocationLabel(v);
        locations = (await ctx.run(() => api.locations())) ?? locations;
        refreshLocationSelects([l.name, v]);
        renderLocations();
        if (n) await ctx.refreshList();
      };
      name.onchange = commitRename;
      name.onkeydown = (ev) => {
        if (ev.key === "Enter") {
          ev.preventDefault();
          name.blur();
        }
      };
      const move = (d: -1 | 1) => async () => {
        const names = ls.map((x) => x.name);
        const j = i + d;
        if (j < 0 || j >= names.length) return;
        [names[i], names[j]] = [names[j]!, names[i]!];
        await ctx.run(() => api.locationsReorder(names));
        await loadLocations();
        renderLocations();
      };
      const up = el("button", { title: "上へ", disabled: i === 0 }, "↑");
      up.onclick = move(-1);
      const down = el("button", { title: "下へ", disabled: i === ls.length - 1 }, "↓");
      down.onclick = move(1);
      const label = el("button", { class: locLabel === l.name ? "on" : "", title: "この場所のラベル（QR を読むと、ここのパーツ一覧がスマホで開きます）" }, "ラベル");
      label.onclick = async () => {
        await showLocationLabel(locLabel === l.name ? null : l.name);
        renderLocations();
      };
      const asking = locConfirm === l.name;
      const del = el(
        "button",
        { class: asking ? "danger on" : "danger", title: "一覧から外す（パーツの場所はそのまま）" },
        asking ? (l.count ? `外す？（${l.count} 件で使用中）` : "外す？") : "外す",
      );
      del.onclick = async () => {
        if (!asking) {
          locConfirm = l.name;
          renderLocations();
          return;
        }
        locConfirm = null;
        await ctx.run(() => api.locationRemove(l.name));
        if (locLabel === l.name) void showLocationLabel(null);
        ctx.toast(l.count ? `「${l.name}」を一覧から外しました（${l.count} 件のパーツの場所はそのまま）` : `「${l.name}」を一覧から外しました`);
        await loadLocations();
        renderLocations();
      };
      return el(
        "li",
        {},
        name,
        el("span", { class: "count", title: "この場所のパーツ（アーカイブ含む）" }, `${l.count} 件`),
        up,
        down,
        label,
        del,
      );
    }),
  );
}

async function addLocation() {
  const input = $<HTMLInputElement>("#loc-new");
  const name = input.value.trim();
  if (!name) return input.focus();
  const ls = await ctx.run(() => api.locationAdd(name));
  if (!ls) return;
  locations = ls;
  input.value = "";
  refreshLocationSelects();
  // プルダウンから開いたなら、追加した場所を選んでおく
  if (locTarget?.isConnected) {
    locTarget.value = name;
    locTarget.dataset.prev = name;
  }
  renderLocations();
  input.focus();
  ctx.toast(`「${name}」を追加しました`);
}

export function initLocations(c: LocationsCtx) {
  ctx = c;
  $("#loc-add").onclick = () => void addLocation();
  $<HTMLInputElement>("#loc-new").onkeydown = (ev) => {
    if (ev.key === "Enter") {
      ev.preventDefault();
      void addLocation();
    }
  };
  $("#loc-print").onclick = () => void printLocation();
  const len = $<HTMLSelectElement>("#loc-len");
  len.value = localStorage.getItem(LEN_KEY) ?? "40";
  len.onchange = () => {
    localStorage.setItem(LEN_KEY, len.value);
    void showLocationLabel(locLabel);
  };
  $("#loc-close").onclick = () => $<HTMLDialogElement>("#locations").close();
}
