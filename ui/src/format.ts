// DOM に依存しない小さな関数（ui/tests でテストする）
import type { Category, PartInput, StockLog, UsbInfo } from "./api";

export const emptyInput = (): PartInput => ({
  name: "",
  category: "",
  value: "",
  package: "",
  location: "",
  qty: 0,
  min_qty: 0,
  datasheet_url: "",
  notes: "",
});

/** 1 行 ceil(w/8) バイト・MSB が左・1＝黒 を画素ごとの真偽に */
export function unpackBits(w: number, h: number, bits: number[]): boolean[] {
  const wb = Math.ceil(w / 8);
  const out = new Array<boolean>(w * h).fill(false);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const b = bits[y * wb + (x >> 3)] ?? 0;
      out[y * w + x] = (b & (0x80 >> (x & 7))) !== 0;
    }
  }
  return out;
}

/** "+3" "-2" "5" を整数に。読めなければ null */
export function parseDelta(s: string): number | null {
  const t = s.trim().replace(/^＋/, "+").replace(/^[−ー－]/, "-");
  if (!/^[+-]?\d+$/.test(t)) return null;
  const n = Number(t);
  return Number.isSafeInteger(n) && n !== 0 ? n : null;
}

const SOURCE: Record<string, string> = { pc: "PC", phone: "スマホ", create: "登録", edit: "編集" };

export function logLabel(l: StockLog): string {
  const who = SOURCE[l.source] ?? l.source;
  return l.reason && l.reason !== who ? `${who}・${l.reason}` : who;
}

export function signed(n: number): string {
  return n > 0 ? `+${n}` : `${n}`;
}

/** 分類の選択肢。いまの値が一覧にない（古い自由入力など）ときは残す */
export function categoryOptions(cats: Category[], current: string): { value: string; label: string }[] {
  const opts = [{ value: "", label: "（未分類）" }, ...cats.map((c) => ({ value: c.code, label: `${c.code}  ${c.name}` }))];
  if (current && !cats.some((c) => c.code === current)) opts.push({ value: current, label: `${current}（一覧外）` });
  return opts;
}

/** 値・パッケージの入力欄に出す例 */
export function hintsFor(cats: Category[], code: string): { value: string; package: string } {
  const c = cats.find((x) => x.code === code);
  return c ? { value: `例: ${c.value_hint}`, package: `例: ${c.package_hint}` } : { value: "", package: "" };
}

/** ヘッダーの USB の表示（adb reverse でつないだスマホ） */
export function usbLabel(u: UsbInfo): { text: string; cls: string; title: string } {
  if (!u.adb || u.devices.length === 0) return { text: "", cls: "", title: "" };
  const ok = u.devices.filter((d) => d.ok);
  const bad = u.devices.find((d) => !d.ok);
  if (ok.length) {
    const names = ok.map((d) => d.model || d.serial).join(", ");
    return { text: `USB: ${names}`, cls: "ok", title: "スマホのアプリは 127.0.0.1 で PC につながります" };
  }
  return { text: "USB: 未許可", cls: "warn", title: bad?.error ?? "" };
}
