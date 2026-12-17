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

// コマンドは機能ごとのモジュールに分け、ここでまとめて登録する。
// 各モジュールは `use super::*;` で、下の共通の型（AppState など）と use をそのまま使う
mod settings;
mod parts;
mod labels;
mod printer;
mod server;
mod syncing;
mod usb;

use settings::*;
use parts::*;
use labels::*;
use printer::*;
use server::*;
use syncing::*;
use usb::*;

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
    /// USB でつないだスマホ（adb reverse）
    usb: Mutex<UsbInfo>,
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
                usb: Mutex::new(UsbInfo::default()),
                data_dir: dir.clone(),
                sync_lock: Mutex::new(()),
            });
            start_server(app.handle(), db, port);
            start_usb_watch(app.handle());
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
            usb_info,
            sync_now,
            sync_resolve,
            data_dir,
            app_quit,
            qr_matrix,
            print_bitmap,
            print_calibration,
            locations_list,
            location_add,
            location_rename,
            location_remove,
            locations_reorder,
            location_preview,
            print_location_labels,
        ])
        .run(tauri::generate_context!())
        .expect("アプリを起動できませんでした");
}
