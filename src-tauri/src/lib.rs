//! デスクトップアプリ：在庫 DB・Q30 印刷・スマホ向け Web サーバ（LAN）を 1 つにまとめる。

use inventory::{Column, Db, Part, PartInput, StockLog};
use phomemo::ble::{self, Found, Printer};
use phomemo::proto::{self, Media, Notify, Query, Rotate};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

struct Connected {
    printer: Printer,
    found: Found,
}

struct AppState {
    db: Arc<Mutex<Db>>,
    printer: tokio::sync::Mutex<Option<Connected>>,
    font: OnceLock<Result<label::Font, String>>,
    server: Mutex<ServerInfo>,
    /// アプリのデータフォルダ（DB・同期用クローン・バックアップ）
    data_dir: PathBuf,
    /// 同期は同時に 1 つだけ
    sync_lock: Mutex<()>,
}

impl AppState {
    fn db(&self) -> std::sync::MutexGuard<'_, Db> {
        self.db.lock().unwrap_or_else(|p| p.into_inner())
    }
    fn font(&self) -> CmdResult<&label::Font> {
        self.font
            .get_or_init(|| label::find_font().map_err(err))
            .as_ref()
            .map_err(|e| e.clone())
    }
}

// ---------- 設定 ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Settings {
    /// QR に入れる URL の頭（例 http://192.168.0.10:8080）
    base_url: String,
    /// "12x30" / "12x40"
    label_size: String,
    /// 前回つないだプリンタの MAC（空なら探す）
    printer_addr: String,
    port: u16,
    /// 参考：いまの LAN の IP
    lan_ip: String,
    /// "system" / "light" / "dark"
    #[serde(default)]
    theme: String,
    /// 同期先の git リポジトリ（空なら同期しない）。例 git@github.com:you/tanaoroshi-data.git
    #[serde(default)]
    sync_url: String,
}

/// LAN 側の IP（UDP の connect はパケットを送らない）
fn lan_ip() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

fn load_settings(db: &Db) -> Settings {
    let get = |k: &str| db.setting(k).ok().flatten().unwrap_or_default();
    let port = get("port").parse().unwrap_or(8080);
    let ip = lan_ip().unwrap_or_else(|| "127.0.0.1".into());
    let base = get("base_url");
    let size = get("label_size");
    let theme = get("theme");
    Settings {
        theme: if theme.is_empty() { "system".into() } else { theme },
        base_url: if base.is_empty() { format!("http://{ip}:{port}") } else { base },
        label_size: if size.is_empty() { "12x30".into() } else { size },
        printer_addr: get("printer_addr"),
        sync_url: get("sync_url"),
        port,
        lan_ip: ip,
    }
}

#[tauri::command]
fn settings_get(st: State<AppState>) -> Settings {
    load_settings(&st.db())
}

#[tauri::command]
fn settings_set(st: State<AppState>, s: Settings) -> CmdResult<Settings> {
    let db = st.db();
    db.set_setting("base_url", s.base_url.trim()).map_err(err)?;
    db.set_setting("label_size", &s.label_size).map_err(err)?;
    db.set_setting("printer_addr", s.printer_addr.trim()).map_err(err)?;
    db.set_setting("port", &s.port.to_string()).map_err(err)?;
    let theme = if ["system", "light", "dark"].contains(&s.theme.as_str()) { s.theme.as_str() } else { "system" };
    db.set_setting("theme", theme).map_err(err)?;
    db.set_setting("sync_url", s.sync_url.trim()).map_err(err)?;
    Ok(load_settings(&db))
}

// ---------- パーツ ----------

#[tauri::command]
fn parts_list(st: State<AppState>, q: String, include_archived: bool) -> CmdResult<Vec<Part>> {
    st.db().list(&q, include_archived).map_err(err)
}

#[derive(Serialize)]
struct PartDetail {
    part: Part,
    logs: Vec<StockLog>,
}

#[tauri::command]
fn part_get(st: State<AppState>, id: i64) -> CmdResult<PartDetail> {
    let db = st.db();
    Ok(PartDetail { part: db.get(id).map_err(err)?, logs: db.logs(id, 30).map_err(err)? })
}

#[tauri::command]
fn part_create(st: State<AppState>, input: PartInput) -> CmdResult<Part> {
    st.db().create(&input).map_err(err)
}

#[tauri::command]
fn part_update(st: State<AppState>, id: i64, input: PartInput) -> CmdResult<Part> {
    st.db().update(id, &input).map_err(err)
}

#[tauri::command]
fn part_adjust(st: State<AppState>, id: i64, delta: i64, reason: String) -> CmdResult<Part> {
    st.db().adjust(id, delta, &reason, "pc").map_err(err)
}

#[tauri::command]
fn part_archive(st: State<AppState>, id: i64, archived: bool) -> CmdResult<Part> {
    st.db().set_archived(id, archived).map_err(err)
}

#[tauri::command]
fn categories() -> Vec<inventory::Category> {
    inventory::CATEGORIES.to_vec()
}

#[derive(Serialize)]
struct Suggestions {
    categories: Vec<String>,
    packages: Vec<String>,
    locations: Vec<String>,
}

#[tauri::command]
fn suggestions(st: State<AppState>) -> CmdResult<Suggestions> {
    let db = st.db();
    Ok(Suggestions {
        categories: db.distinct(Column::Category).map_err(err)?,
        packages: db.distinct(Column::Package).map_err(err)?,
        locations: db.distinct(Column::Location).map_err(err)?,
    })
}

// ---------- ラベル ----------

/// パーツ → ラベルの内容（名前 / 値 / パッケージ / #ID 場所。空の行は詰める。最大 4 行）
fn label_content(p: &Part, base_url: &str) -> label::Content {
    let mut lines: Vec<String> = [&p.name, &p.value, &p.package]
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .cloned()
        .collect();
    lines.push(format!("#{} {}", p.id, p.location).trim().to_string());
    lines.truncate(label::MAX_LINES);
    label::Content { qr: label::part_url(base_url, p.id), lines }
}

fn render_label(st: &AppState, id: i64) -> CmdResult<(phomemo::Bitmap, String)> {
    let (part, settings) = {
        let db = st.db();
        (db.get(id).map_err(err)?, load_settings(&db))
    };
    let spec = label::Spec::from_size(&settings.label_size).unwrap_or_default();
    let content = label_content(&part, &settings.base_url);
    let bmp = label::render(&spec, &content, st.font()?).map_err(err)?;
    Ok((bmp, content.qr))
}

#[derive(Serialize)]
struct Preview {
    w: usize,
    h: usize,
    /// 1 行 ceil(w/8) バイト、MSB が左、1＝黒
    bits: Vec<u8>,
    qr: String,
}

#[tauri::command]
async fn label_preview(st: State<'_, AppState>, id: i64) -> CmdResult<Preview> {
    let (bmp, qr) = render_label(&st, id)?;
    let (_, bits) = bmp.pack();
    Ok(Preview { w: bmp.w, h: bmp.h, bits, qr })
}

// ---------- プリンタ ----------

#[derive(Serialize, Default)]
struct PrinterStatus {
    connected: bool,
    name: String,
    address: String,
    battery: Option<u8>,
    paper_ok: Option<bool>,
    firmware: String,
}

#[derive(Serialize)]
struct FoundDto {
    name: String,
    address: String,
    rssi: Option<i16>,
}

#[tauri::command]
async fn printer_scan() -> CmdResult<Vec<FoundDto>> {
    let list = ble::scan(6).await.map_err(err)?;
    Ok(list
        .into_iter()
        .filter(|f| f.looks_like_phomemo())
        .map(|f| FoundDto { name: f.name.clone().unwrap_or_default(), address: f.address.clone(), rssi: f.rssi })
        .collect())
}

async fn query_status(c: &mut Connected) -> PrinterStatus {
    let mut s = PrinterStatus {
        connected: c.printer.is_connected().await,
        name: c.found.name.clone().unwrap_or_default(),
        address: c.found.address.clone(),
        ..Default::default()
    };
    if !s.connected {
        return s;
    }
    for q in [Query::Battery, Query::Paper, Query::Firmware] {
        if let Ok(msgs) = c.printer.query(q, Duration::from_millis(500)).await {
            for m in msgs {
                for n in proto::parse_notify(&m) {
                    match n {
                        Notify::Battery(b) => s.battery = Some(b),
                        Notify::PaperOut(out) => s.paper_ok = Some(!out),
                        Notify::Firmware(f) => s.firmware = f,
                        _ => {}
                    }
                }
            }
        }
    }
    s
}

/// つながっていなければつなぐ。target は MAC か空（設定 → Phomemo らしい 1 台）
async fn ensure_connected<'a>(
    st: &'a AppState,
    target: Option<String>,
) -> CmdResult<tokio::sync::MutexGuard<'a, Option<Connected>>> {
    let mut g = st.printer.lock().await;
    if let Some(c) = g.as_ref()
        && c.printer.is_connected().await
        && target.as_deref().is_none_or(|t| t.eq_ignore_ascii_case(&c.found.address))
    {
        return Ok(g);
    }
    if let Some(mut old) = g.take() {
        old.printer.disconnect().await.ok();
    }
    let addr = target.filter(|t| !t.is_empty()).or_else(|| {
        let a = load_settings(&st.db()).printer_addr;
        (!a.is_empty()).then_some(a)
    });
    let found = ble::find(addr.as_deref(), 10).await.map_err(|e| {
        format!("{e}\n（スマホの公式アプリがつながっていると見つかりません）")
    })?;
    let printer = Printer::connect(&found).await.map_err(err)?;
    st.db().set_setting("printer_addr", &found.address).ok();
    *g = Some(Connected { printer, found });
    Ok(g)
}

#[tauri::command]
async fn printer_connect(st: State<'_, AppState>, address: Option<String>) -> CmdResult<PrinterStatus> {
    let mut g = ensure_connected(&st, address).await?;
    Ok(query_status(g.as_mut().expect("接続済み")).await)
}

#[tauri::command]
async fn printer_status(st: State<'_, AppState>) -> CmdResult<PrinterStatus> {
    let mut g = st.printer.lock().await;
    match g.as_mut() {
        Some(c) => Ok(query_status(c).await),
        None => Ok(PrinterStatus::default()),
    }
}

#[tauri::command]
async fn printer_disconnect(st: State<'_, AppState>) -> CmdResult<()> {
    if let Some(mut c) = st.printer.lock().await.take() {
        c.printer.disconnect().await.map_err(err)?;
    }
    Ok(())
}

#[derive(Clone, Serialize)]
struct PrintProgress {
    index: usize,
    total: usize,
    id: i64,
    sent: usize,
    bytes: usize,
}

#[tauri::command]
async fn print_labels(app: AppHandle, st: State<'_, AppState>, ids: Vec<i64>, copies: u16) -> CmdResult<usize> {
    // 先に全部描いておく（途中で描けないものがあれば印刷前に止める）
    let mut jobs = Vec::new();
    for id in &ids {
        let (bmp, _) = render_label(&st, *id)?;
        jobs.push((*id, proto::build_job(&bmp, Rotate::Cw, 6, Media::Gap)));
    }
    let mut g = ensure_connected(&st, None).await?;
    let c = g.as_mut().expect("接続済み");
    // 用紙の確認
    if let Ok(msgs) = c.printer.query(Query::Paper, Duration::from_millis(500)).await
        && msgs.iter().any(|m| proto::parse_notify(m).contains(&Notify::PaperOut(true)))
    {
        return Err("用紙がありません".into());
    }
    let total = jobs.len();
    for (index, (id, job)) in jobs.iter().enumerate() {
        let app2 = app.clone();
        let res = c
            .printer
            .print(job, copies.max(1), move |sent, bytes| {
                app2.emit("print-progress", PrintProgress { index, total, id: *id, sent, bytes }).ok();
            })
            .await;
        if let Err(e) = res {
            let disconnected = !c.printer.is_connected().await;
            if disconnected {
                *g = None;
            }
            return Err(format!("#{id} の印刷中に失敗しました（{index}/{total} 枚完了）: {e}"));
        }
        // 用紙切れの通知が来ていないか
        let msgs = c.printer.collect(Duration::from_millis(200)).await;
        if msgs.iter().any(|m| proto::parse_notify(m).contains(&Notify::PaperOut(true))) {
            return Err(format!("用紙がなくなりました（{}/{total} 枚完了）", index + 1));
        }
    }
    Ok(total)
}

// ---------- サーバ ----------

#[derive(Debug, Clone, Serialize, Default)]
struct ServerInfo {
    listening: bool,
    port: u16,
    error: String,
}

#[tauri::command]
fn server_info(st: State<AppState>) -> ServerInfo {
    st.server.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

fn start_server(app: &AppHandle, db: Arc<Mutex<Db>>, port: u16) {
    let handle = app.clone();
    let shared = web::Shared {
        db,
        on_change: Arc::new(move |id| {
            handle.emit("part-changed", id).ok();
        }),
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let addr = std::net::SocketAddr::from(([0, 0, 0, 0], port));
        {
            let st = app.state::<AppState>();
            let mut s = st.server.lock().unwrap_or_else(|p| p.into_inner());
            *s = ServerInfo { listening: true, port, error: String::new() };
        }
        if let Err(e) = web::serve(addr, shared).await {
            let st = app.state::<AppState>();
            let mut s = st.server.lock().unwrap_or_else(|p| p.into_inner());
            *s = ServerInfo { listening: false, port, error: e.to_string() };
            app.emit("server-error", e.to_string()).ok();
        }
    });
}

// ---------- 同期（GitHub などの git リポジトリ） ----------

/// 終了時の同期が済んだら true（もう一度閉じる要求が来たらそのまま閉じる）
static QUIT_OK: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
struct SyncResult {
    /// off / up_to_date / pushed / pulled / push_failed / conflict
    kind: String,
    message: String,
    local_parts: usize,
    remote_parts: usize,
}

impl SyncResult {
    fn new(kind: &str, message: impl Into<String>) -> SyncResult {
        SyncResult { kind: kind.into(), message: message.into(), local_parts: 0, remote_parts: 0 }
    }
}

fn host_name() -> String {
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .unwrap_or_else(|| "pc".into())
}

/// URL ごとに別のクローンを使う（同期先を変えても混ざらない）
fn clone_dir(data_dir: &std::path::Path, url: &str) -> PathBuf {
    let name: String = url.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    data_dir.join("sync").join(name)
}

fn run_sync(app: &AppHandle, keep: Option<sync::Keep>) -> CmdResult<SyncResult> {
    let st = app.state::<AppState>();
    let _guard = st.sync_lock.try_lock().map_err(|_| "同期中です".to_string())?;
    let url = load_settings(&st.db()).sync_url;
    if url.is_empty() {
        return Ok(SyncResult::new("off", "同期先が設定されていません"));
    }
    let mut repo = sync::Repo::new(clone_dir(&st.data_dir, &url), &url);
    let host = host_name();
    repo.author = format!("Tanaoroshi ({host})");
    let (snap, stamp) = {
        let db = st.db();
        (db.export_all().map_err(err)?, db.now_stamp().map_err(err)?)
    };
    let msg = format!("{host} {stamp}（{} 件）", snap.parts.len());
    let out = match keep {
        None => repo.sync(&snap, &msg),
        Some(k) => repo.resolve(k, &snap, &msg),
    }
    .map_err(err)?;
    Ok(match out {
        sync::Outcome::UpToDate => SyncResult::new("up_to_date", "最新です"),
        sync::Outcome::Pushed => SyncResult::new("pushed", "この PC の変更を送りました"),
        sync::Outcome::PushFailed { message } => SyncResult::new(
            "push_failed",
            format!("送れませんでした。次の同期でもう一度送ります（{message}）"),
        ),
        sync::Outcome::Pulled { snapshot } => {
            // 置き換える前に、いまの DB を残しておく
            let backups = st.data_dir.join("backups");
            std::fs::create_dir_all(&backups).map_err(err)?;
            let mut db = st.db();
            db.backup_to(&backups.join(format!("parts-{stamp}.db"))).map_err(err)?;
            db.replace_all(&snapshot).map_err(err)?;
            drop(db);
            app.emit("data-replaced", ()).ok();
            SyncResult::new("pulled", format!("ほかの PC の変更を受け取りました（{} 件）", snapshot.parts.len()))
        }
        sync::Outcome::Conflict { local_parts, remote_parts } => SyncResult {
            kind: "conflict".into(),
            message: "この PC とリポジトリの両方で変更があります".into(),
            local_parts,
            remote_parts,
        },
    })
}

#[tauri::command]
async fn sync_now(app: AppHandle) -> CmdResult<SyncResult> {
    tauri::async_runtime::spawn_blocking(move || run_sync(&app, None)).await.map_err(err)?
}

/// keep: "local"（この PC を残す）/ "remote"（リポジトリを残す）
#[tauri::command]
async fn sync_resolve(app: AppHandle, keep: sync::Keep) -> CmdResult<SyncResult> {
    tauri::async_runtime::spawn_blocking(move || run_sync(&app, Some(keep))).await.map_err(err)?
}

#[tauri::command]
fn data_dir(st: State<AppState>) -> String {
    st.data_dir.display().to_string()
}

/// 食い違いを片付けたあとで閉じる（もう同期しない）
#[tauri::command]
fn app_quit(app: AppHandle) {
    QUIT_OK.store(true, Ordering::SeqCst);
    app.exit(0);
}

/// 閉じるときに同期する。食い違いがあれば閉じずに画面で選んでもらう
fn on_close(window: &tauri::Window, api: &tauri::CloseRequestApi) {
    if QUIT_OK.load(Ordering::SeqCst) {
        return;
    }
    let app = window.app_handle().clone();
    if load_settings(&app.state::<AppState>().db()).sync_url.is_empty() {
        return;
    }
    api.prevent_close();
    app.emit("sync-closing", ()).ok();
    std::thread::spawn(move || {
        let r = run_sync(&app, None);
        if let Ok(res) = &r {
            if res.kind == "conflict" {
                app.emit("sync-conflict", res.clone()).ok();
                return;
            }
        }
        if let Err(e) = &r {
            if e == "同期中です" {
                // 画面からの同期が終わるのを待ってもらう
                app.emit("sync-busy", ()).ok();
                return;
            }
            eprintln!("終了時の同期に失敗: {e}");
        }
        QUIT_OK.store(true, Ordering::SeqCst);
        app.exit(0);
    });
}

/// 旧 ID（io.github.bunnmei.partsmanagement）のデータがあれば、新しい場所へコピーする（元は残す）
fn migrate_old_data(dir: &std::path::Path) {
    let new_db = dir.join("parts.db");
    if new_db.exists() {
        return;
    }
    let Some(old_dir) = dir.parent().map(|p| p.join("io.github.bunnmei.partsmanagement")) else { return };
    let old_db = old_dir.join("parts.db");
    if !old_db.exists() {
        return;
    }
    // WAL に残っている分も含めて 1 つのファイルにまとめてからコピーする
    if let Ok(old) = Db::open(&old_db) {
        drop(old); // 開いて閉じると WAL がチェックポイントされる
    }
    match std::fs::copy(&old_db, &new_db) {
        Ok(_) => eprintln!("旧データをコピーしました: {} → {}", old_db.display(), new_db.display()),
        Err(e) => eprintln!("旧データをコピーできません: {e}"),
    }
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            migrate_old_data(&dir);
            let db = Db::open(&dir.join("parts.db"))?;
            let port = load_settings(&db).port;
            let db = Arc::new(Mutex::new(db));
            app.manage(AppState {
                db: db.clone(),
                printer: tokio::sync::Mutex::new(None),
                font: OnceLock::new(),
                server: Mutex::new(ServerInfo::default()),
                data_dir: dir.clone(),
                sync_lock: Mutex::new(()),
            });
            start_server(app.handle(), db, port);
            // フォントは重いので先に読んでおく
            let h = app.handle().clone();
            std::thread::spawn(move || {
                let _ = h.state::<AppState>().font();
            });
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                on_close(w, api);
            }
        })
        .invoke_handler(tauri::generate_handler![
            settings_get,
            settings_set,
            parts_list,
            part_get,
            part_create,
            part_update,
            part_adjust,
            part_archive,
            suggestions,
            categories,
            label_preview,
            printer_scan,
            printer_connect,
            printer_status,
            printer_disconnect,
            print_labels,
            server_info,
            sync_now,
            sync_resolve,
            data_dir,
            app_quit,
        ])
        .run(tauri::generate_context!())
        .expect("アプリを起動できませんでした");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_lines_from_part() {
        let mut db = Db::open_in_memory().unwrap();
        let p = db
            .create(&PartInput {
                name: "NE555".into(),
                value: "タイマー".into(),
                package: "DIP-8".into(),
                location: "箱B-1".into(),
                ..Default::default()
            })
            .unwrap();
        let c = label_content(&p, "http://192.168.0.10:8080");
        assert_eq!(c.qr, "HTTP://192.168.0.10:8080/P/1");
        assert_eq!(c.lines, vec!["NE555", "タイマー", "DIP-8", "#1 箱B-1"]);
        let p2 = db.create(&PartInput { name: "x".into(), ..Default::default() }).unwrap();
        assert_eq!(label_content(&p2, "http://h").lines, vec!["x", "#2"]);
    }
}
