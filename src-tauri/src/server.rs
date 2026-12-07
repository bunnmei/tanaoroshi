//! スマホ向けの Web サーバ（LAN）

use super::*;

#[derive(Debug, Clone, Serialize, Default)]
pub struct ServerInfo {
    listening: bool,
    port: u16,
    error: String,
}

#[tauri::command]
pub fn server_info(st: State<AppState>) -> ServerInfo {
    st.server.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

pub fn start_server(app: &AppHandle, db: Arc<Mutex<Db>>, port: u16) {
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
