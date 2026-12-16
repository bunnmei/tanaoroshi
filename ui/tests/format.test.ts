import { describe, expect, it } from "vitest";
import { categoryOptions, hintsFor, logLabel, parseDelta, signed, unpackBits, usbLabel } from "../src/format";

describe("unpackBits", () => {
  it("MSB が左・行は ceil(w/8) バイト", () => {
    // w=10, h=1 → 2 バイト。左端と右端が黒
    const px = unpackBits(10, 1, [0x80, 0x40]);
    expect(px[0]).toBe(true);
    expect(px[9]).toBe(true);
    expect(px.filter(Boolean).length).toBe(2);
  });
});

describe("parseDelta", () => {
  it.each([
    ["-5", -5],
    ["+20", 20],
    ["3", 3],
    ["−2", -2],
    ["＋4", 4],
    ["0", null],
    ["abc", null],
    ["", null],
  ])("%s → %s", (s, n) => expect(parseDelta(s)).toBe(n));
});

describe("表示", () => {
  it("signed", () => {
    expect(signed(3)).toBe("+3");
    expect(signed(-1)).toBe("-1");
  });
  it("logLabel", () => {
    const base = { id: 1, part_id: 1, delta: -1, qty_after: 1, at: "" };
    expect(logLabel({ ...base, reason: "", source: "phone" })).toBe("スマホ");
    expect(logLabel({ ...base, reason: "基板A", source: "pc" })).toBe("PC・基板A");
  });
});

describe("分類", () => {
  const cats = [{ code: "R", name: "抵抗", value_hint: "10k", package_hint: "0603" }];
  it("一覧外の値は残す", () => {
    expect(categoryOptions(cats, "R").map((o) => o.value)).toEqual(["", "R"]);
    expect(categoryOptions(cats, "抵抗").at(-1)).toEqual({ value: "抵抗", label: "抵抗（一覧外）" });
  });
  it("例", () => {
    expect(hintsFor(cats, "R")).toEqual({ value: "例: 10k", package: "例: 0603" });
    expect(hintsFor(cats, "")).toEqual({ value: "", package: "" });
  });
});

describe("usbLabel", () => {
  const dev = (o: Partial<{ serial: string; model: string; ok: boolean; error: string }>) => ({
    serial: "S1",
    model: "",
    ok: false,
    error: "",
    ...o,
  });
  it("つながっていなければ出さない", () => {
    expect(usbLabel({ adb: false, devices: [] }).text).toBe("");
    expect(usbLabel({ adb: true, devices: [] }).text).toBe("");
  });
  it("使えるスマホは機種名（無ければ serial）", () => {
    expect(usbLabel({ adb: true, devices: [dev({ model: "Pixel 9", ok: true })] })).toMatchObject({ text: "USB: Pixel 9", cls: "ok" });
    expect(usbLabel({ adb: true, devices: [dev({ ok: true })] }).text).toBe("USB: S1");
  });
  it("許可待ちは警告", () => {
    const l = usbLabel({ adb: true, devices: [dev({ error: "許可してください" })] });
    expect(l).toMatchObject({ text: "USB: 未許可", cls: "warn", title: "許可してください" });
  });
});
