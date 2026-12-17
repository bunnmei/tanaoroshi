// レイヤー（重なりの一覧）
import { $, el } from "../dom";
import { select } from "./edit";
import { elementTitle, type El } from "./model";
import { st } from "./state";

const KIND_ICON: Record<El["kind"], string> = { text: "T", qr: "▦", image: "🖼", rect: "▭" };

export function renderLayers() {
  const list = $("#d-layers");
  const items = [...st.design.elements].reverse().map((e) => {
    const li = el(
      "li",
      { class: e.id === st.selected ? "current" : "", title: "クリックで選ぶ" },
      el("span", { class: "kind" }, KIND_ICON[e.kind]),
      el("span", { class: "name" }, elementTitle(e)),
    );
    li.onclick = () => select(e.id);
    return li;
  });
  list.replaceChildren(...items);
  if (!items.length) list.append(el("li", { class: "empty" }, "まだ何もありません"));
}
