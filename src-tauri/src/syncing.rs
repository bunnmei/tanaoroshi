//! git リポジトリとの同期（起動・終了時と画面の「同期」ボタン）

use super::*;

/// 終了時の同期が済んだら true（もう一度閉じる要求が来たらそのまま閉じる）
pub static QUIT_OK: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
pub struct SyncResult {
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

/// この PC の名前（同期の記録に使う）。Linux は /etc/hostname、Windows は COMPUTERNAME、
/// macOS は `scutil --get ComputerName`
pub fn host_name() -> String {
    let ok = |s: String| Some(s.trim().to_string()).filter(|s| !s.is_empty());
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .and_then(ok)
        .or_else(|| std::env::var("COMPUTERNAME").ok().and_then(ok))
        .or_else(|| std::env::var("HOSTNAME").ok().and_then(ok))
        .or_else(|| {
            let out = sync::background_command(if cfg!(target_os = "macos") { "scutil" } else { "hostname" })
                .args(if cfg!(target_os = "macos") { &["--get", "ComputerName"][..] } else { &[][..] })
                .output()
                .ok()?;
            ok(String::from_utf8_lossy(&out.stdout).into_owned())
        })
        .unwrap_or_else(|| "pc".into())
}

/// URL ごとに別のクローンを使う（同期先を変えても混ざらない）
pub fn clone_dir(data_dir: &std::path::Path, url: &str) -> PathBuf {
    let name: String = url.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    data_dir.join("sync").join(name)
}

pub fn run_sync(app: &AppHandle, keep: Option<sync::Keep>) -> CmdResult<SyncResult> {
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
pub async fn sync_now(app: AppHandle) -> CmdResult<SyncResult> {
    tauri::async_runtime::spawn_blocking(move || run_sync(&app, None)).await.map_err(err)?
}

/// keep: "local"（この PC を残す）/ "remote"（リポジトリを残す）
#[tauri::command]
pub async fn sync_resolve(app: AppHandle, keep: sync::Keep) -> CmdResult<SyncResult> {
    tauri::async_runtime::spawn_blocking(move || run_sync(&app, Some(keep))).await.map_err(err)?
}

#[tauri::command]
pub fn data_dir(st: State<AppState>) -> String {
    st.data_dir.display().to_string()
}

/// 食い違いを片付けたあとで閉じる（もう同期しない）
#[tauri::command]
pub fn app_quit(app: AppHandle) {
    QUIT_OK.store(true, Ordering::SeqCst);
    app.exit(0);
}

/// 閉じるときに同期する。食い違いがあれば閉じずに画面で選んでもらう
pub fn on_close(window: &tauri::Window, api: &tauri::CloseRequestApi) {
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
        if let Ok(res) = &r
            && res.kind == "conflict"
        {
            app.emit("sync-conflict", res.clone()).ok();
            return;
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
