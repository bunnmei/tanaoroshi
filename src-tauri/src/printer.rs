//! Q30 との接続と、描いたジョブの印刷

use super::*;

#[derive(Serialize, Default)]
pub struct PrinterStatus {
    connected: bool,
    name: String,
    address: String,
    battery: Option<u8>,
    paper_ok: Option<bool>,
    firmware: String,
}

#[derive(Serialize)]
pub struct FoundDto {
    name: String,
    address: String,
    rssi: Option<i16>,
}

#[tauri::command]
pub async fn printer_scan() -> CmdResult<Vec<FoundDto>> {
    let list = ble::scan(6).await.map_err(err)?;
    Ok(list
        .into_iter()
        .filter(|f| f.looks_like_phomemo())
        .map(|f| FoundDto { name: f.name.clone().unwrap_or_default(), address: f.address.clone(), rssi: f.rssi })
        .collect())
}

pub async fn query_status(c: &mut Connected) -> PrinterStatus {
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
pub async fn ensure_connected<'a>(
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
pub async fn printer_connect(st: State<'_, AppState>, address: Option<String>) -> CmdResult<PrinterStatus> {
    let mut g = ensure_connected(&st, address).await?;
    Ok(query_status(g.as_mut().expect("接続済み")).await)
}

#[tauri::command]
pub async fn printer_status(st: State<'_, AppState>) -> CmdResult<PrinterStatus> {
    let mut g = st.printer.lock().await;
    match g.as_mut() {
        Some(c) => Ok(query_status(c).await),
        None => Ok(PrinterStatus::default()),
    }
}

#[tauri::command]
pub async fn printer_disconnect(st: State<'_, AppState>) -> CmdResult<()> {
    if let Some(mut c) = st.printer.lock().await.take() {
        c.printer.disconnect().await.map_err(err)?;
    }
    Ok(())
}

#[derive(Clone, Serialize)]
pub struct PrintProgress {
    index: usize,
    total: usize,
    id: i64,
    sent: usize,
    bytes: usize,
}

/// 通知の中で最後に来た用紙の有無（true＝なし）。古い通知が混ざっていても今の状態を返す
fn last_paper_out(msgs: &[Vec<u8>]) -> Option<bool> {
    msgs.iter()
        .flat_map(|m| proto::parse_notify(m))
        .filter_map(|n| match n {
            Notify::PaperOut(out) => Some(out),
            _ => None,
        })
        .next_back()
}

/// 描いておいたジョブを順に印刷する。id は進み具合の表示用（ラベル作成画面は 0）
pub async fn run_jobs(app: &AppHandle, st: &AppState, jobs: Vec<(i64, proto::Job)>, copies: u16) -> CmdResult<usize> {
    let mut g = ensure_connected(st, None).await?;
    let c = g.as_mut().expect("接続済み");
    // 用紙の確認
    // ロール交換時の「なし→あり」の通知が溜まっていることがあるので、いちばん新しい値で判断する
    if let Ok(msgs) = c.printer.query(Query::Paper, Duration::from_millis(500)).await
        && last_paper_out(&msgs) == Some(true)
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
            let what = if *id > 0 { format!("#{id} の") } else { String::new() };
            return Err(format!("{what}印刷中に失敗しました（{index}/{total} 枚完了）: {e}"));
        }
        // 用紙切れの通知が来ていないか
        let msgs = c.printer.collect(Duration::from_millis(200)).await;
        if last_paper_out(&msgs) == Some(true) {
            return Err(format!("用紙がなくなりました（{}/{total} 枚完了）", index + 1));
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::last_paper_out;

    #[test]
    fn paper_uses_latest_notify() {
        // ロール交換：外した（88）→入れた（89）の順に溜まっていたら「あり」
        let msgs = vec![vec![0x1A, 0x06, 0x88], vec![0x1A, 0x06, 0x89], vec![0x01, 0x01]];
        assert_eq!(last_paper_out(&msgs), Some(false));
        assert_eq!(last_paper_out(&[vec![0x1A, 0x06, 0x88]]), Some(true));
        assert_eq!(last_paper_out(&[vec![0x01, 0x01]]), None);
    }
}
