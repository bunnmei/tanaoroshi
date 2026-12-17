//! スマホ用のページと API。PC アプリの中で LAN（0.0.0.0:8080）に公開する。
//! - GET  /               パーツの検索と一覧
//! - GET  /p/{id}, /P/{id} パーツのページ（QR はこの URL。大文字の /P/ も受ける）
//! - GET  /api/parts?q=    JSON
//! - GET  /api/parts/{id}  JSON（パーツと直近の記録）
//! - POST /api/parts/{id}/adjust  {"delta": -1, "reason": "…"} → パーツ
//! - GET  /api/locations         保管場所の一覧 [{"name","count"}]
//! - POST /api/parts/{id}/location {"location": "箱A-3"} → パーツ（一覧にない名前は一覧にも足す）
//! - POST /api/parts/{id}/show    PC の画面にそのパーツの詳細を出す（Android で QR を読んだとき）
//!
//! 認証はない。家の LAN の中だけで使う前提。

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use inventory::{Db, Part, StockLog};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

/// 在庫が変わったときに呼ぶ（PC の画面を更新するため）
pub type OnChange = Arc<dyn Fn(i64) + Send + Sync>;
/// スマホから「このパーツを PC に出して」と言われたときに呼ぶ
pub type OnShow = Arc<dyn Fn(i64) + Send + Sync>;

#[derive(Clone)]
pub struct Shared {
    pub db: Arc<Mutex<Db>>,
    pub on_change: OnChange,
    pub on_show: OnShow,
}

pub fn router(s: Shared) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/p/{id}", get(part_page))
        .route("/P/{id}", get(part_page))
        .route("/l/{name}", get(location_page))
        .route("/L/{name}", get(location_page))
        .route("/api/info", get(api_info))
        .route("/api/parts", get(api_list))
        .route("/api/parts/{id}", get(api_get))
        .route("/api/parts/{id}/adjust", post(api_adjust))
        .route("/api/parts/{id}/show", post(api_show))
        .route("/api/parts/{id}/location", post(api_set_location))
        .route("/api/locations", get(api_locations))
        .with_state(s)
}

/// `addr` で待ち受ける（終わらない）
pub async fn serve(addr: std::net::SocketAddr, s: Shared) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, router(s)).await
}

struct AppError(StatusCode, String);

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

impl From<inventory::Error> for AppError {
    fn from(e: inventory::Error) -> Self {
        let code = match e {
            inventory::Error::NotFound(_) | inventory::Error::NoLocation(_) => StatusCode::NOT_FOUND,
            inventory::Error::Negative { .. } | inventory::Error::EmptyName | inventory::Error::Duplicate(_) => {
                StatusCode::BAD_REQUEST
            }
            inventory::Error::Sql(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        AppError(code, e.to_string())
    }
}

fn lock(s: &Shared) -> std::sync::MutexGuard<'_, Db> {
    s.db.lock().unwrap_or_else(|p| p.into_inner())
}

/// Android アプリの接続確認用
async fn api_info() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "app": "tanaoroshi",
        // 2：/api/parts/{id}/show を追加
        // 3：/api/locations と /api/parts/{id}/location を追加
        "api": 3,
        "categories": inventory::CATEGORIES.iter().map(|c| serde_json::json!({"code": c.code, "name": c.name})).collect::<Vec<_>>(),
    }))
}

#[derive(Deserialize, Default)]
struct ListQuery {
    #[serde(default)]
    q: String,
}

async fn api_list(State(s): State<Shared>, Query(q): Query<ListQuery>) -> Result<Json<Vec<Part>>, AppError> {
    Ok(Json(lock(&s).list(&q.q, false)?))
}

#[derive(Serialize)]
struct PartWithLogs {
    part: Part,
    logs: Vec<StockLog>,
}

async fn api_get(State(s): State<Shared>, Path(id): Path<i64>) -> Result<Json<PartWithLogs>, AppError> {
    let db = lock(&s);
    Ok(Json(PartWithLogs { part: db.get(id)?, logs: db.logs(id, 10)? }))
}

#[derive(Deserialize)]
struct AdjustBody {
    delta: i64,
    #[serde(default)]
    reason: String,
}

async fn api_adjust(
    State(s): State<Shared>,
    Path(id): Path<i64>,
    Json(b): Json<AdjustBody>,
) -> Result<Json<Part>, AppError> {
    let p = lock(&s).adjust(id, b.delta, &b.reason, "phone")?;
    (s.on_change)(id);
    Ok(Json(p))
}

async fn api_locations(State(s): State<Shared>) -> Result<Json<Vec<inventory::Location>>, AppError> {
    Ok(Json(lock(&s).locations()?))
}

#[derive(Deserialize)]
struct LocationBody {
    #[serde(default)]
    location: String,
}

async fn api_set_location(
    State(s): State<Shared>,
    Path(id): Path<i64>,
    Json(b): Json<LocationBody>,
) -> Result<Json<Part>, AppError> {
    let p = lock(&s).set_location(id, &b.location)?;
    (s.on_change)(id);
    Ok(Json(p))
}

/// PC の画面にパーツの詳細を出す。無い ID は 404（PC の画面は変えない）
async fn api_show(State(s): State<Shared>, Path(id): Path<i64>) -> Result<Json<Part>, AppError> {
    let p = lock(&s).get(id)?;
    (s.on_show)(id);
    Ok(Json(p))
}

/// HTML に入れる文字を逃がす
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

const CSS: &str = r#"
*{box-sizing:border-box}body{margin:0;font-family:system-ui,sans-serif;background:#f4f4f2;color:#1d1d1b}
main{max-width:520px;margin:0 auto;padding:16px}a{color:#2b5fd9}
h1{font-size:1.4rem;margin:.2rem 0}.sub{color:#666;margin:.2rem 0}.id{color:#888;font-size:.9rem}
.card{background:#fff;border-radius:12px;padding:14px;margin:12px 0;box-shadow:0 1px 3px #0001}
.qty{font-size:3.2rem;font-weight:700;text-align:center;margin:.2rem 0}.low{color:#c0392b}
.min{text-align:center;color:#888}
.btns{display:grid;grid-template-columns:repeat(4,1fr);gap:8px}
button{font-size:1.2rem;padding:14px 0;border:0;border-radius:10px;background:#e8e8e4;color:#1d1d1b}
button.minus{background:#fde4e1}button.plus{background:#e1f3e4}button:active{opacity:.6}
.row{display:flex;gap:8px;margin-top:10px}.row input{flex:1;min-width:0;font-size:1.1rem;padding:10px;border:1px solid #ccc;border-radius:10px}
table{width:100%;border-collapse:collapse;font-size:.9rem}td{padding:6px 4px;border-bottom:1px solid #eee}
td.n{text-align:right;white-space:nowrap}.toast{position:fixed;left:50%;bottom:24px;transform:translateX(-50%);background:#333;color:#fff;padding:10px 18px;border-radius:20px;display:none}
.err{color:#c0392b}ul.list{list-style:none;padding:0;margin:0}ul.list li{border-bottom:1px solid #eee}
ul.list a{display:flex;justify-content:space-between;padding:12px 4px;text-decoration:none;color:inherit}
form.search{display:flex;gap:8px}details summary{cursor:pointer;font-weight:600}.row select{flex:1;min-width:0;font-size:1.1rem;padding:10px;border:1px solid #ccc;border-radius:10px;background:#fff}.row button{padding:10px 14px}form.search input{flex:1;font-size:1.1rem;padding:10px;border:1px solid #ccc;border-radius:10px}
"#;

fn page(title: &str, body: &str) -> Html<String> {
    Html(format!(
        r#"<!doctype html><html lang="ja"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{}</title><style>{CSS}</style></head><body><main>{body}</main></body></html>"#,
        esc(title)
    ))
}

/// パーツの一覧（li）。場所のページでは場所を省く
fn part_items(parts: &[Part], with_location: bool) -> String {
    let mut items = String::new();
    for p in parts {
        let loc = if with_location { p.location.as_str() } else { "" };
        let detail = [p.category.as_str(), p.value.as_str(), p.package.as_str(), loc]
            .iter()
            .filter(|v| !v.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" / ");
        items += &format!(
            r#"<li><a href="/p/{id}"><span><span class="id">#{id}</span> {name}<br><small class="sub">{detail}</small></span><b class="{low}">{qty}</b></a></li>"#,
            id = p.id,
            name = esc(&p.name),
            detail = esc(&detail),
            low = if p.is_low() { "low" } else { "" },
            qty = p.qty
        );
    }
    if parts.is_empty() {
        items = "<li class=\"sub\">見つかりません</li>".into();
    }
    items
}

async fn index(State(s): State<Shared>, Query(q): Query<ListQuery>) -> Result<Html<String>, AppError> {
    let parts = lock(&s).list(&q.q, false)?;
    let items = part_items(&parts, true);
    Ok(page(
        "パーツ一覧",
        &format!(
            r#"<h1>パーツ</h1><form class="search"><input name="q" value="{q}" placeholder="名前・値・場所・#ID"><button>検索</button></form>
<div class="card"><ul class="list">{items}</ul></div>"#,
            q = esc(&q.q)
        ),
    ))
}

/// 保管場所のラベルの QR から開くページ：その場所のパーツ一覧
async fn location_page(State(s): State<Shared>, Path(name): Path<String>) -> Result<Html<String>, AppError> {
    let parts: Vec<Part> = lock(&s).list("", false)?.into_iter().filter(|p| p.location == name).collect();
    let items = part_items(&parts, false);
    Ok(page(
        &name,
        &format!(
            r#"<p class="id"><a href="/">一覧</a> · 保管場所</p><h1>{n}</h1><p class="sub">{c} 種類</p>
<div class="card"><ul class="list">{items}</ul></div>"#,
            n = esc(&name),
            c = parts.len()
        ),
    ))
}

async fn part_page(State(s): State<Shared>, Path(id): Path<i64>) -> Response {
    let (p, logs, locs) = {
        let db = lock(&s);
        match (db.get(id), db.logs(id, 10), db.locations()) {
            (Ok(p), Ok(l), Ok(locs)) => (p, l, locs),
            _ => {
                return (
                    StatusCode::NOT_FOUND,
                    page("見つかりません", &format!(r#"<h1>#{id} は登録されていません</h1><p><a href="/">一覧へ</a></p>"#)),
                )
                    .into_response();
            }
        }
    };
    let sub = [p.value.as_str(), p.package.as_str()]
        .iter()
        .filter(|v| !v.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" / ");
    let mut rows = String::new();
    for l in &logs {
        rows += &format!(
            r#"<tr><td>{at}</td><td>{reason}</td><td class="n">{delta:+}</td><td class="n">→ {after}</td></tr>"#,
            at = esc(&l.at[5..16.min(l.at.len())]),
            reason = esc(if l.reason.is_empty() { &l.source } else { &l.reason }),
            delta = l.delta,
            after = l.qty_after
        );
    }
    let ds = if p.datasheet_url.is_empty() {
        String::new()
    } else {
        format!(r#"<p><a href="{u}" target="_blank" rel="noopener">データシート</a></p>"#, u = esc(&p.datasheet_url))
    };
    let notes = if p.notes.is_empty() { String::new() } else { format!("<p>{}</p>", esc(&p.notes).replace('\n', "<br>")) };
    // 場所を変える：一覧から選ぶ（今の場所が一覧になければ先頭に足す）
    let mut opts = String::from(r#"<option value="">（場所なし）</option>"#);
    let mut names: Vec<&str> = locs.iter().map(|l| l.name.as_str()).collect();
    if !p.location.is_empty() && !names.contains(&p.location.as_str()) {
        names.insert(0, &p.location);
    }
    for n in names {
        opts += &format!(
            r#"<option value="{v}"{sel}>{v}</option>"#,
            v = esc(n),
            sel = if n == p.location { " selected" } else { "" }
        );
    }
    let archived = if p.archived { r#"<p class="err">アーカイブ済み</p>"# } else { "" };
    let body = format!(
        r#"<p class="id"><a href="/">一覧</a> · #{id}{cat}</p>
<h1>{name}</h1><p class="sub">{sub}</p><p class="sub">場所: {loc}</p>{archived}
<details class="card"><summary>場所を変える</summary>
  <div class="row"><select id="loc">{opts}</select><button id="loc-save">変える</button></div>
  <div class="row"><input id="loc-new" placeholder="新しい場所（一覧にも追加）"><button id="loc-add">追加して変える</button></div>
  <p class="err" id="loc-err"></p>
</details>
<div class="card">
  <div class="qty {low}" id="qty">{qty}</div>
  <div class="min">{min}</div>
  <div class="btns">
    <button class="minus" data-d="-10">−10</button><button class="minus" data-d="-1">−1</button>
    <button class="plus" data-d="1">+1</button><button class="plus" data-d="10">+10</button>
  </div>
  <div class="row"><input id="n" type="number" inputmode="numeric" min="1" placeholder="数"><input id="reason" placeholder="理由（任意）"></div>
  <div class="row"><button class="minus" style="flex:1" id="use">使う</button><button class="plus" style="flex:1" id="add">補充</button></div>
  <p class="err" id="err"></p>
</div>
{ds}{notes}
<div class="card"><b>記録</b><table>{rows}</table></div>
<div class="toast" id="toast"></div>
<script>
const id={id};
async function adj(delta){{
  const reason=document.getElementById('reason').value;
  const r=await fetch('/api/parts/'+id+'/adjust',{{method:'POST',headers:{{'Content-Type':'application/json'}},body:JSON.stringify({{delta,reason}})}});
  const j=await r.json();
  if(!r.ok){{document.getElementById('err').textContent=j.error||'失敗しました';return}}
  sessionStorage.setItem('toast',(delta>0?'+':'')+delta+' → '+j.qty);
  location.reload();
}}
async function setLoc(location){{
  const r=await fetch('/api/parts/'+id+'/location',{{method:'POST',headers:{{'Content-Type':'application/json'}},body:JSON.stringify({{location}})}});
  const j=await r.json();
  if(!r.ok){{document.getElementById('loc-err').textContent=j.error||'失敗しました';return}}
  sessionStorage.setItem('toast','場所 → '+(j.location||'なし'));
  location.reload();
}}
document.getElementById('loc-save').onclick=()=>setLoc(document.getElementById('loc').value);
document.getElementById('loc-add').onclick=()=>{{const v=document.getElementById('loc-new').value.trim();if(v)setLoc(v)}};
document.querySelectorAll('.btns button').forEach(b=>b.onclick=()=>adj(Number(b.dataset.d)));
const n=()=>Math.abs(parseInt(document.getElementById('n').value||'0',10));
document.getElementById('use').onclick=()=>{{if(n())adj(-n())}};
document.getElementById('add').onclick=()=>{{if(n())adj(n())}};
const t=sessionStorage.getItem('toast');
if(t){{sessionStorage.removeItem('toast');const e=document.getElementById('toast');e.textContent=t;e.style.display='block';setTimeout(()=>e.style.display='none',1800)}}
</script>"#,
        id = p.id,
        cat = if p.category.is_empty() { String::new() } else { format!(" · {}", esc(&inventory::category_label(&p.category))) },
        name = esc(&p.name),
        sub = esc(&sub),
        loc = if p.location.is_empty() { "—".into() } else { esc(&p.location) },
        opts = opts,
        low = if p.is_low() { "low" } else { "" },
        qty = p.qty,
        min = if p.min_qty > 0 { format!("最低 {}", p.min_qty) } else { String::new() },
    );
    page(&p.name, &body).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use inventory::PartInput;
    use std::sync::atomic::{AtomicI64, Ordering};
    use tower::ServiceExt;

    fn app() -> (Router, Arc<AtomicI64>) {
        let (r, changed, _) = app_with_show();
        (r, changed)
    }

    fn app_with_show() -> (Router, Arc<AtomicI64>, Arc<AtomicI64>) {
        let mut db = Db::open_in_memory().unwrap();
        db.create(&PartInput { name: "NE555 <IC>".into(), location: "箱a 3".into(), qty: 5, min_qty: 3, ..Default::default() })
            .unwrap();
        let changed = Arc::new(AtomicI64::new(0));
        let c = changed.clone();
        let shown = Arc::new(AtomicI64::new(0));
        let sh = shown.clone();
        let s = Shared {
            db: Arc::new(Mutex::new(db)),
            on_change: Arc::new(move |id| c.store(id, Ordering::SeqCst)),
            on_show: Arc::new(move |id| sh.store(id, Ordering::SeqCst)),
        };
        (router(s), changed, shown)
    }

    #[tokio::test]
    async fn location_api() {
        let (app, changed) = app();
        let r = app.clone().oneshot(Request::get("/api/locations").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert!(!body(r).await.contains("棚B"));
        let req = Request::post("/api/parts/1/location")
            .header("content-type", "application/json")
            .body(Body::from(r#"{"location":"棚B"}"#))
            .unwrap();
        let r = app.clone().oneshot(req).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert!(body(r).await.contains(r#""location":"棚B""#));
        assert_eq!(changed.load(Ordering::SeqCst), 1);
        let r = app.clone().oneshot(Request::get("/api/locations").body(Body::empty()).unwrap()).await.unwrap();
        assert!(body(r).await.contains("棚B"), "一覧にも足される");
        let html = body(app.oneshot(Request::get("/p/1").body(Body::empty()).unwrap()).await.unwrap()).await;
        assert!(html.contains(r#"<option value="棚B" selected>"#), "{html}");
    }

    #[tokio::test]
    async fn show_api() {
        let (app, changed, shown) = app_with_show();
        let r = app.clone().oneshot(Request::post("/api/parts/1/show").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert!(body(r).await.contains(r#""id":1"#));
        assert_eq!(shown.load(Ordering::SeqCst), 1);
        assert_eq!(changed.load(Ordering::SeqCst), 0, "在庫は変えない");
        shown.store(0, Ordering::SeqCst);
        let r = app.oneshot(Request::post("/api/parts/99/show").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
        assert_eq!(shown.load(Ordering::SeqCst), 0, "無いパーツは出さない");
    }

    async fn body(r: Response) -> String {
        String::from_utf8(r.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
    }

    #[tokio::test]
    async fn part_page_upper_and_lower() {
        let (app, _) = app();
        for path in ["/p/1", "/P/1"] {
            let r = app.clone().oneshot(Request::get(path).body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(r.status(), StatusCode::OK);
            let html = body(r).await;
            assert!(html.contains("NE555 &lt;IC&gt;"), "HTML が逃がされていない");
        }
        let r = app.oneshot(Request::get("/p/99").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn location_page_lists_parts_there() {
        let (app, _) = app();
        // label::location_url("…", "箱a 3") と同じ形（英大文字以外は %XX）
        let r = app.clone().oneshot(Request::get("/L/%E7%AE%B1%61%203").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        let html = body(r).await;
        assert!(html.contains("NE555 &lt;IC&gt;") && html.contains("箱a 3"), "{html}");
        let r = app.oneshot(Request::get("/l/%E7%AE%B1").body(Body::empty()).unwrap()).await.unwrap();
        assert!(body(r).await.contains("見つかりません"));
    }

    #[tokio::test]
    async fn adjust_api() {
        let (app, changed) = app();
        let req = |d: i64| {
            Request::post("/api/parts/1/adjust")
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"delta":{d},"reason":"test"}}"#)))
                .unwrap()
        };
        let r = app.clone().oneshot(req(-3)).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert!(body(r).await.contains(r#""qty":2"#));
        assert_eq!(changed.load(Ordering::SeqCst), 1);
        let r = app.clone().oneshot(req(-5)).await.unwrap();
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        let r = app.oneshot(Request::get("/api/parts/1").body(Body::empty()).unwrap()).await.unwrap();
        let j = body(r).await;
        assert!(j.contains(r#""reason":"test""#));
    }

    #[tokio::test]
    async fn info_for_android() {
        let (app, _) = app();
        let r = app.oneshot(Request::get("/api/info").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        let v: serde_json::Value = serde_json::from_str(&body(r).await).unwrap();
        assert_eq!(v["app"], "tanaoroshi");
        assert_eq!(v["categories"][0]["code"], "R");
    }

    #[tokio::test]
    async fn index_search() {
        let (app, _) = app();
        let r = app.clone().oneshot(Request::get("/?q=555").body(Body::empty()).unwrap()).await.unwrap();
        assert!(body(r).await.contains("/p/1"));
        let r = app.oneshot(Request::get("/?q=zzz").body(Body::empty()).unwrap()).await.unwrap();
        assert!(body(r).await.contains("見つかりません"));
    }
}
