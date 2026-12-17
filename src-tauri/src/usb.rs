//! USB でつないだ Android と PC をつなぐ。
//! `adb reverse tcp:<port> tcp:<port>` をかけると、スマホの 127.0.0.1:<port> が PC のサーバに届く。
//! つながっているスマホを数秒ごとに見て、かかっていなければかけ直す（抜き差し・adb の再起動で消えるため）。

use super::*;
use std::process::Stdio;
use sync::background_command;

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct UsbDevice {
    pub serial: String,
    /// 機種名（取れなければ空）
    pub model: String,
    /// reverse がかかっていて、スマホから 127.0.0.1 で使える
    pub ok: bool,
    /// 使えない理由（USB デバッグの許可待ちなど）
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct UsbInfo {
    /// adb が見つかった
    pub adb: bool,
    pub devices: Vec<UsbDevice>,
}

#[tauri::command]
pub fn usb_info(st: State<AppState>) -> UsbInfo {
    st.usb.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

/// adb を探す。PATH → $ANDROID_HOME → Android Studio の既定の SDK の順
fn find_adb() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "adb.exe" } else { "adb" };
    let works = |p: &std::path::Path| {
        background_command(p).arg("version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
    };
    let mut cands: Vec<PathBuf> = vec!["adb".into()];
    for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(d) = std::env::var_os(var) {
            cands.push(PathBuf::from(d).join("platform-tools").join(exe));
        }
    }
    // Android Studio が SDK を入れる場所（Linux / macOS / Windows）
    if let Some(h) = std::env::var_os("HOME") {
        let h = PathBuf::from(h);
        cands.push(h.join("Android/Sdk/platform-tools").join(exe));
        cands.push(h.join("Library/Android/sdk/platform-tools").join(exe));
    }
    if let Some(d) = std::env::var_os("LOCALAPPDATA") {
        cands.push(PathBuf::from(d).join("Android\\Sdk\\platform-tools").join(exe));
    }
    cands.into_iter().find(|p| works(p))
}

fn adb(adb: &std::path::Path, args: &[&str]) -> Option<String> {
    let out = background_command(adb).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `adb devices` の出力 → (serial, 状態)。状態は device / unauthorized / offline など
pub fn parse_devices(out: &str) -> Vec<(String, String)> {
    out.lines()
        .skip_while(|l| !l.starts_with("List of devices"))
        .skip(1)
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            Some((it.next()?.to_string(), it.next()?.to_string()))
        })
        .collect()
}

/// `adb reverse --list` に、このポートの転送があるか
pub fn has_reverse(list: &str, port: u16) -> bool {
    let want = format!("tcp:{port} tcp:{port}");
    list.lines().any(|l| l.trim_end().ends_with(&want))
}

/// 1 台ぶん：reverse がかかっていなければかける
fn ensure_reverse(adb_path: &std::path::Path, serial: &str, port: u16) -> Result<(), String> {
    let list = adb(adb_path, &["-s", serial, "reverse", "--list"]).unwrap_or_default();
    if has_reverse(&list, port) {
        return Ok(());
    }
    let spec = format!("tcp:{port}");
    adb(adb_path, &["-s", serial, "reverse", &spec, &spec])
        .map(|_| ())
        .ok_or_else(|| "adb reverse に失敗しました".to_string())
}

pub fn start_usb_watch(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut models: std::collections::HashMap<String, String> = Default::default();
        let mut adb_path: Option<PathBuf> = None;
        let mut tick: u32 = 0;
        loop {
            // adb が無いときは 30 秒ごとに探し直す（あとから入れたとき用）
            if adb_path.is_none() && tick.is_multiple_of(10) {
                adb_path = find_adb();
            }
            tick = tick.wrapping_add(1);
            let port = {
                let st = app.state::<AppState>();
                let s = st.server.lock().unwrap_or_else(|p| p.into_inner());
                if s.listening { s.port } else { 0 }
            };
            let mut lost = false;
            let info = match (&adb_path, port) {
                (None, _) => UsbInfo { adb: false, devices: vec![] },
                // サーバがまだ起動していない
                (Some(_), 0) => UsbInfo { adb: true, devices: vec![] },
                (Some(a), port) => {
                    let list = adb(a, &["devices"]).map(|o| parse_devices(&o));
                    lost = list.is_none(); // 消された・壊れた
                    let devices = list
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(serial, state)| {
                            let mut d = UsbDevice { serial: serial.clone(), ..Default::default() };
                            match state.as_str() {
                                "device" => {
                                    d.model = models
                                        .entry(serial.clone())
                                        .or_insert_with(|| {
                                            adb(a, &["-s", &serial, "shell", "getprop", "ro.product.model"])
                                                .map(|s| s.trim().to_string())
                                                .unwrap_or_default()
                                        })
                                        .clone();
                                    match ensure_reverse(a, &serial, port) {
                                        Ok(()) => d.ok = true,
                                        Err(e) => d.error = e,
                                    }
                                }
                                "unauthorized" => d.error = "スマホで「USB デバッグを許可」してください".into(),
                                other => d.error = format!("状態: {other}"),
                            }
                            d
                        })
                        .collect();
                    UsbInfo { adb: true, devices }
                }
            };
            if lost {
                adb_path = None;
            }
            let changed = {
                let st = app.state::<AppState>();
                let mut cur = st.usb.lock().unwrap_or_else(|p| p.into_inner());
                let c = *cur != info;
                *cur = info.clone();
                c
            };
            if changed {
                app.emit("usb-changed", info).ok();
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_output() {
        let out = "* daemon started successfully\nList of devices attached\nABC123\tdevice\nXYZ\tunauthorized\n\n";
        assert_eq!(
            parse_devices(out),
            vec![("ABC123".into(), "device".into()), ("XYZ".into(), "unauthorized".into())]
        );
        assert!(parse_devices("List of devices attached\n\n").is_empty());
    }

    #[test]
    fn reverse_list() {
        assert!(has_reverse("UsbFfs tcp:8080 tcp:8080\n", 8080));
        assert!(!has_reverse("UsbFfs tcp:8081 tcp:8081\n", 8080));
        assert!(!has_reverse("", 8080));
    }
}
