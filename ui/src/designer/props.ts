// プロパティ欄：選んでいる要素の細かい設定（未選択なら操作の説明）
import { $, el, onTextInput } from "../dom";
import { dotsToMm, mmToDots } from "./bitmap";
import { changed, duplicate, moveLayer, pickFile, remove, replaceImage } from "./edit";
import { commit } from "./history";
import { renderLayers } from "./layers";
import { FONTS, HEAD_DOTS, labelWidth, type El } from "./model";
import { showWarning } from "./stage";
import { sel, st, unprintable } from "./state";
import { button, check, dropdown, field, num, range, segmented } from "./widgets";

/** 位置と大きさ（mm）。ドラッグ中に値だけ書き換えるため id を付ける */
function geometry(e: El) {
  const mk = (key: "x" | "y" | "w" | "h", label: string) => {
    const i = num(dotsToMm(e[key]), (v) => (e[key] = Math.max(key === "w" || key === "h" ? 4 : -999, mmToDots(v))), {
      step: 0.5,
    });
    i.id = `d-geo-${key}`;
    return el("label", { class: "mini" }, el("span", {}, label), i);
  };
  return el(
    "div",
    { class: "geometry" },
    el("div", { class: "row4" }, mk("x", "X"), mk("y", "Y"), mk("w", "幅"), mk("h", "高さ")),
    el("small", {}, "単位は mm（8 ドット = 1 mm）。ラベルは縦 12 mm。"),
  );
}

/** 位置と大きさの欄を、選んでいる要素に合わせる（入力中の欄はそのまま） */
export function updateGeometryInputs() {
  const e = sel();
  if (!e) return;
  for (const k of ["x", "y", "w", "h"] as const) {
    const i = document.getElementById(`d-geo-${k}`) as HTMLInputElement | null;
    if (i && document.activeElement !== i) i.value = String(dotsToMm(e[k]));
  }
}

function alignButtons(e: El) {
  const W = labelWidth(st.design);
  // 左右の端は、印刷できる範囲の端にそろえる
  const { start, end } = unprintable();
  const set = (f: () => void) => () => {
    f();
    updateGeometryInputs();
    commit();
  };
  return el(
    "div",
    { class: "align-grid" },
    button("⇤", set(() => (e.x = start)), "左端へ"),
    button("↔", set(() => (e.x = Math.round((W - e.w) / 2))), "左右の真ん中へ"),
    button("⇥", set(() => (e.x = W - end - e.w)), "右端へ"),
    button("⤒", set(() => (e.y = 0)), "上端へ"),
    button("↕", set(() => (e.y = Math.round((HEAD_DOTS - e.h) / 2))), "上下の真ん中へ"),
    button("⤓", set(() => (e.y = HEAD_DOTS - e.h)), "下端へ"),
    button(
      "全体",
      set(() => Object.assign(e, { x: start, y: 0, w: W - start - end, h: HEAD_DOTS })),
      "ラベルいっぱいに広げる（印刷されない端は除く）",
    ),
    button(
      "高さ",
      set(() => Object.assign(e, { y: 0, h: HEAD_DOTS })),
      "高さをラベルいっぱいに",
    ),
  );
}

/** 文字（テキスト・QR の中身）の入力欄 */
function textArea(e: El & { text: string }, id?: string) {
  const ta = el("textarea", { rows: 3, value: e.text, ...(id ? { id } : {}) });
  onTextInput(ta, () => {
    e.text = ta.value;
    renderLayers();
    changed();
  });
  return ta;
}

function renderHelp(box: HTMLElement) {
  box.replaceChildren(
    el("h3", {}, "ラベル"),
    el(
      "p",
      { class: "hint" },
      "左の「＋」から文字・QR・画像を追加します。ラベルの上のものをクリックすると、ここで細かく調整できます。",
    ),
    el(
      "ul",
      { class: "hint keys" },
      el("li", {}, "ドラッグで移動、四隅で大きさ変更（Shift で比率を保つ）"),
      el("li", {}, "真ん中に近づけると吸い付きます（Alt で吸い付かない）"),
      el("li", {}, "矢印キーで 1 ドット、Shift＋矢印で 1 mm"),
      el("li", {}, "Delete で削除、Ctrl+D で複製、Ctrl+Z で元に戻す"),
      el("li", {}, "画像ファイルはドロップや Ctrl+V でも追加できます"),
    ),
  );
}

/** 種類ごとの設定 */
function kindFields(e: El): Node[] {
  const parts: Node[] = [];
  if (e.kind === "text") {
    parts.push(field("文字（改行で複数行）", textArea(e, "d-text")));
    parts.push(
      field(
        "フォント",
        dropdown(
          e.font,
          FONTS.map((f) => [f.value, f.label] as [string, string]),
          (v) => (e.font = v),
        ),
      ),
    );
    parts.push(
      field(
        e.fit ? "大きさの上限（ドット）" : "大きさ（ドット）",
        num(e.size, (v) => (e.size = Math.max(6, Math.min(96, v))), { min: 6, max: 96 }),
        "8 ドット = 1 mm。12 mm のラベルなら 1 行 60〜80、4 行で 20 前後",
      ),
    );
    parts.push(
      el(
        "div",
        { class: "checks" },
        check("太字", e.bold, (v) => (e.bold = v)),
        check("枠に合わせて縮める", e.fit, (v) => (e.fit = v), true),
      ),
    );
    parts.push(
      field(
        "揃え",
        segmented(
          e.align,
          [
            ["left", "左", "左揃え"],
            ["center", "中", "中央揃え"],
            ["right", "右", "右揃え"],
          ],
          (v) => (e.align = v),
        ),
      ),
    );
    parts.push(field("行の間隔", range(e.lineHeight, 0.8, 1.6, 0.05, (v) => (e.lineHeight = v))));
    parts.push(field("線の太さ", range(e.threshold, 60, 230, 5, (v) => (e.threshold = v)), "右ほど太く。小さい文字がかすれるときに"));
  } else if (e.kind === "qr") {
    parts.push(field("中身（URL・文字）", textArea(e), "長いほどマスが細かくなります。12 mm なら英数字 30 文字くらいまでが読みやすい"));
    parts.push(
      field(
        "誤り訂正",
        dropdown(
          e.ec,
          [
            ["L", "L（7%・いちばん粗い）"],
            ["M", "M（15%・ふつう）"],
            ["Q", "Q（25%）"],
            ["H", "H（30%・汚れに強い）"],
          ],
          (v) => (e.ec = v),
        ),
      ),
    );
  } else if (e.kind === "image") {
    parts.push(
      el(
        "div",
        { class: "row" },
        el("span", { class: "filename", title: e.name }, e.name || "画像"),
        button("置き換え…", () => pickFile((f) => void replaceImage(e, f))),
      ),
    );
    parts.push(
      field(
        "白黒にする方法",
        dropdown(
          e.mode,
          [
            ["threshold", "くっきり（ロゴ・線画・SVG）"],
            ["dither", "写真（点の濃淡）"],
          ],
          (v) => (e.mode = v),
        ),
      ),
    );
    parts.push(field("濃さ", range(e.threshold, 30, 230, 5, (v) => (e.threshold = v)), "右ほど黒く"));
    parts.push(
      el(
        "div",
        { class: "checks" },
        check("比率を保つ", e.keepAspect, (v) => (e.keepAspect = v)),
        button("元の比率に戻す", () => {
          e.w = Math.max(4, Math.round(e.h * e.aspect));
          updateGeometryInputs();
          commit();
        }),
      ),
    );
  } else {
    parts.push(el("div", { class: "checks" }, check("塗りつぶす", e.fill, (v) => (e.fill = v), true)));
    if (!e.fill) parts.push(field("線の太さ（ドット）", num(e.stroke, (v) => (e.stroke = Math.max(1, v)), { min: 1, max: 40 })));
    parts.push(field("角の丸み（ドット）", num(e.radius, (v) => (e.radius = Math.max(0, v)), { min: 0, max: 48 })));
  }
  if (e.kind !== "rect") parts.push(el("div", { class: "checks" }, check("白抜き（枠の中を反転）", e.invert, (v) => (e.invert = v))));
  return parts;
}

export function renderProps() {
  const box = $("#d-props");
  const e = sel();
  if (!e) return renderHelp(box);
  const title = { text: "テキスト", qr: "QR コード", image: "画像", rect: e.kind === "rect" && e.fill ? "線・塗り" : "枠" }[
    e.kind
  ];
  box.replaceChildren(
    el("h3", {}, title),
    el("p", { class: "warn", id: "d-warning", hidden: true }),
    ...kindFields(e),
    el("h4", {}, "位置と大きさ"),
    geometry(e),
    alignButtons(e),
    el("h4", {}, "重なり"),
    el(
      "div",
      { class: "row" },
      button("前へ", () => moveLayer(e.id, 1), "上に重ねる"),
      button("後ろへ", () => moveLayer(e.id, -1), "下に回す"),
      button("複製", duplicate, "Ctrl+D"),
      button("削除", remove, "Delete", "danger"),
    ),
  );
  showWarning();
}
