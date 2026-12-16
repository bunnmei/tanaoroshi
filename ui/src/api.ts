// Rust 側（src-tauri/src/lib.rs）のコマンドと型
import { invoke } from "@tauri-apps/api/core";

export interface PartInput {
  name: string;
  category: string;
  value: string;
  package: string;
  location: string;
  qty: number;
  min_qty: number;
  datasheet_url: string;
  notes: string;
}

export interface Part extends PartInput {
  id: number;
  archived: boolean;
  created_at: string;
  updated_at: string;
}

export interface StockLog {
  id: number;
  part_id: number;
  delta: number;
  qty_after: number;
  reason: string;
  source: string;
  at: string;
}

export interface Settings {
  base_url: string;
  label_size: string;
  printer_addr: string;
  port: number;
  lan_ip: string;
  theme: Theme;
  sync_url: string;
  /** 印刷位置の調整（ドット） */
  offset_x: number;
  offset_y: number;
}

export type SyncKind = "off" | "up_to_date" | "pushed" | "pulled" | "push_failed" | "conflict";

export interface SyncResult {
  kind: SyncKind;
  message: string;
  local_parts: number;
  remote_parts: number;
}

export type Theme = "system" | "light" | "dark";

export interface PrinterStatus {
  connected: boolean;
  name: string;
  address: string;
  battery: number | null;
  paper_ok: boolean | null;
  firmware: string;
}

export interface Preview {
  w: number;
  h: number;
  bits: number[];
  qr: string;
}

export interface Category {
  code: string;
  name: string;
  value_hint: string;
  package_hint: string;
}

export interface ServerInfo {
  listening: boolean;
  port: number;
  error: string;
}

export interface UsbDevice {
  serial: string;
  model: string;
  /** adb reverse がかかっていて、スマホから使える */
  ok: boolean;
  error: string;
}

export interface UsbInfo {
  adb: boolean;
  devices: UsbDevice[];
}

export interface PrintProgress {
  index: number;
  total: number;
  id: number;
  sent: number;
  bytes: number;
}

export interface Location {
  name: string;
  /** この場所のパーツの数（アーカイブ含む） */
  count: number;
}

export const api = {
  settingsGet: () => invoke<Settings>("settings_get"),
  settingsSet: (s: Settings) => invoke<Settings>("settings_set", { s }),
  list: (q: string, includeArchived: boolean) => invoke<Part[]>("parts_list", { q, includeArchived }),
  get: (id: number) => invoke<{ part: Part; logs: StockLog[] }>("part_get", { id }),
  create: (input: PartInput) => invoke<Part>("part_create", { input }),
  update: (id: number, input: PartInput) => invoke<Part>("part_update", { id, input }),
  adjust: (id: number, delta: number, reason: string) => invoke<Part>("part_adjust", { id, delta, reason }),
  archive: (id: number, archived: boolean) => invoke<Part>("part_archive", { id, archived }),
  suggestions: () => invoke<{ packages: string[] }>("suggestions"),
  categories: () => invoke<Category[]>("categories"),
  preview: (id: number) => invoke<Preview>("label_preview", { id }),
  printerConnect: (address?: string) => invoke<PrinterStatus>("printer_connect", { address: address ?? null }),
  printerStatus: () => invoke<PrinterStatus>("printer_status"),
  printerDisconnect: () => invoke<void>("printer_disconnect"),
  print: (ids: number[], copies: number) => invoke<number>("print_labels", { ids, copies }),
  serverInfo: () => invoke<ServerInfo>("server_info"),
  usbInfo: () => invoke<UsbInfo>("usb_info"),
  syncNow: () => invoke<SyncResult>("sync_now"),
  syncResolve: (keep: "local" | "remote") => invoke<SyncResult>("sync_resolve", { keep }),
  dataDir: () => invoke<string>("data_dir"),
  quit: () => invoke<void>("app_quit"),
  qrMatrix: (text: string, ec: string) => invoke<{ size: number; modules: number[] }>("qr_matrix", { text, ec }),
  locations: () => invoke<Location[]>("locations_list"),
  locationAdd: (name: string) => invoke<Location[]>("location_add", { name }),
  locationRename: (old: string, newName: string) => invoke<number>("location_rename", { old, new: newName }),
  locationRemove: (name: string) => invoke<void>("location_remove", { name }),
  locationPreview: (name: string, lenMm: number) => invoke<Preview>("location_preview", { name, lenMm }),
  printLocations: (names: string[], copies: number, lenMm: number) =>
    invoke<number>("print_location_labels", { names, copies, lenMm }),
  locationsReorder: (names: string[]) => invoke<void>("locations_reorder", { names }),
  printCalibration: () => invoke<number>("print_calibration"),
  printBitmap: (w: number, h: number, bits: number[], copies: number) =>
    invoke<number>("print_bitmap", { w, h, bits, copies }),
};
