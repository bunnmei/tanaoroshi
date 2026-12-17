//! 設定（DB の settings テーブル）

use super::*;

/// 調整できる幅（ドット）。±4 mm
pub const MAX_OFFSET: i32 = 32;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// QR に入れる URL の頭（例 http://192.168.0.10:8080）
    pub base_url: String,
    /// "12x30" / "12x40"
    pub label_size: String,
    /// 前回つないだプリンタの MAC（空なら探す）
    pub printer_addr: String,
    pub port: u16,
    /// 参考：いまの LAN の IP
    pub lan_ip: String,
    /// "system" / "light" / "dark"
    #[serde(default)]
    pub theme: String,
    /// 同期先の git リポジトリ（空なら同期しない）。例 git@github.com:you/tanaoroshi-data.git
    #[serde(default)]
    pub sync_url: String,
    /// 印刷位置の調整（ドット、8 ドット = 1 mm）。読む向きで、x は + で右（ラベルの終わり側）、y は + で下
    #[serde(default)]
    pub offset_x: i32,
    #[serde(default)]
    pub offset_y: i32,
}

/// LAN 側の IP（UDP の connect はパケットを送らない）
pub fn lan_ip() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

pub fn load_settings(db: &Db) -> Settings {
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
        offset_x: get("offset_x").parse().unwrap_or(0),
        offset_y: get("offset_y").parse().unwrap_or(0),
        port,
        lan_ip: ip,
    }
}

#[tauri::command]
pub fn settings_get(st: State<AppState>) -> Settings {
    load_settings(&st.db())
}

#[tauri::command]
pub fn settings_set(st: State<AppState>, s: Settings) -> CmdResult<Settings> {
    let db = st.db();
    db.set_setting("base_url", s.base_url.trim()).map_err(err)?;
    db.set_setting("label_size", &s.label_size).map_err(err)?;
    db.set_setting("printer_addr", s.printer_addr.trim()).map_err(err)?;
    db.set_setting("port", &s.port.to_string()).map_err(err)?;
    let theme = if ["system", "light", "dark"].contains(&s.theme.as_str()) { s.theme.as_str() } else { "system" };
    db.set_setting("theme", theme).map_err(err)?;
    db.set_setting("sync_url", s.sync_url.trim()).map_err(err)?;
    db.set_setting("offset_x", &s.offset_x.clamp(-MAX_OFFSET, MAX_OFFSET).to_string()).map_err(err)?;
    db.set_setting("offset_y", &s.offset_y.clamp(-MAX_OFFSET, MAX_OFFSET).to_string()).map_err(err)?;
    Ok(load_settings(&db))
}
