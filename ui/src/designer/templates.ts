// テンプレート：見本と、自分で保存したデザイン（localStorage）
import { $, el } from "../dom";
import { commit, SAVE_FAILED } from "./history";
import { clone, sanitize, type Design } from "./model";
import { SAMPLES } from "./samples";
import { syncSizeUi } from "./size";
import { ctx, st } from "./state";

const TEMPLATES = "designer.templates.v1";

function loadTemplates(): Record<string, Design> {
  try {
    return JSON.parse(localStorage.getItem(TEMPLATES) ?? "{}") as Record<string, Design>;
  } catch {
    return {};
  }
}

export function renderTemplates() {
  const s = $<HTMLSelectElement>("#d-tpl");
  const names = Object.keys(loadTemplates()).sort((a, b) => a.localeCompare(b, "ja"));
  const mine = el("optgroup", { label: "保存したもの" }, ...names.map((n) => el("option", { value: n }, n)));
  if (!names.length) mine.append(el("option", { value: "", disabled: true }, "（まだありません）"));
  s.replaceChildren(
    el("option", { value: "" }, "テンプレートを開く…"),
    el("optgroup", { label: "見本" }, ...SAMPLES.map((x) => el("option", { value: "sample:" + x.key }, "見本: " + x.name))),
    mine,
  );
  $<HTMLButtonElement>("#d-tpl-del").disabled = true;
}

function saveTemplate() {
  const input = $<HTMLInputElement>("#d-tpl-name");
  const name = input.value.trim();
  if (!name) {
    input.focus();
    ctx.toast("テンプレートの名前を入れてください", true);
    return;
  }
  const all = loadTemplates();
  all[name] = clone(st.design);
  try {
    localStorage.setItem(TEMPLATES, JSON.stringify(all));
  } catch {
    ctx.toast(SAVE_FAILED, true);
    return;
  }
  input.value = "";
  renderTemplates();
  ctx.toast(`「${name}」を保存しました`);
}

/** デザインを差し替える（元に戻す で前に戻せる） */
function open(d: Design) {
  st.design = d;
  st.selected = null;
  syncSizeUi();
  commit(true);
}

export function initTemplates() {
  const tpl = $<HTMLSelectElement>("#d-tpl");
  tpl.onchange = async () => {
    const sample = SAMPLES.find((x) => "sample:" + x.key === tpl.value);
    $<HTMLButtonElement>("#d-tpl-del").disabled = !tpl.value || !!sample;
    if (sample) {
      open(await sample.make());
      ctx.toast(`見本「${sample.name}」を開きました（Ctrl+Z で前に戻せます）`);
      tpl.value = "";
      return;
    }
    const d = sanitize(loadTemplates()[tpl.value]);
    if (!d) return;
    open(clone(d));
    $<HTMLInputElement>("#d-tpl-name").value = tpl.value;
    ctx.toast(`「${tpl.value}」を開きました`);
  };
  $("#d-tpl-save").onclick = saveTemplate;
  $<HTMLInputElement>("#d-tpl-name").onkeydown = (ev) => {
    if (ev.key === "Enter") saveTemplate();
  };
  $("#d-tpl-del").onclick = () => {
    const name = tpl.value;
    if (!name) return;
    const all = loadTemplates();
    delete all[name];
    localStorage.setItem(TEMPLATES, JSON.stringify(all));
    renderTemplates();
    ctx.toast(`「${name}」をテンプレートから外しました`);
  };
  renderTemplates();
}
