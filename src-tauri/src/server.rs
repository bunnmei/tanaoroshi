//! スマホ向けの Web サーバ（LAN）

use super::*;

#[derive(Debug, Clone, Serialize, Default)]
pub struct ServerInfo {
    pub(crate) listening: bool,
    pub(crate) port: u16,
    error: String,
}

#[tauri::command]
pub fn server_info(st: State<AppState>) -> ServerInfo {
    st.server.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

pub fn start_server(app: &AppHandle, db: Arc<Mutex<Db>>, port: u16) {
    let handle = app.clone();
    let show = app.clone();
    let shared = web::Shared {
        db,
        on_change: Arc::new(move |id| {
            handle.emit("part-changed", id).ok();
        }),
        // スマホで QR を読んだ：画面を前に出して、そのパーツの詳細を開く
        on_show: Arc::new(move |id| {
            if let Some(w) = show.get_webview_window("main") {
                w.unminimize().ok();
                w.show().ok();
                w.set_focus().ok();
            }
            show.emit("part-show", id).ok();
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
