//! BlueZ（bluer）で Q30 と通信する。Linux 専用。
//!
//! 注意：Q30 は LE 広告のほかに Classic（SPP）でも見える。BlueZ が Classic の情報を持っていると
//! `Device1.Connect` が BR/EDR に行き「No more profiles to connect to」で失敗する。
//! そのためスキャンは必ず LE だけにし、BR/EDR で失敗したらキャッシュを消して LE で再試行する。

use crate::proto::{self, Job, Query};
use bluer::gatt::remote::{Characteristic, CharacteristicWriteRequest};
use bluer::gatt::WriteOp;
use bluer::{Adapter, AdapterEvent, Address, Device, DiscoveryFilter, DiscoveryTransport};
use futures::{StreamExt, pin_mut};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, timeout};
use uuid::Uuid;

pub const SERVICE: Uuid = uuid16(0xFF00);
pub const WRITE: Uuid = uuid16(0xFF02);
pub const NOTIFY: Uuid = uuid16(0xFF03);
/// Q30 の LE 広告に入っているサービス
pub const ADV_SERVICE: Uuid = uuid16(0xAF30);

/// 16bit UUID → 128bit
pub const fn uuid16(v: u16) -> Uuid {
    Uuid::from_u128(((v as u128) << 96) | 0x0000_0000_0000_1000_8000_0080_5f9b_34fb)
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("BLE: {0}")]
    Ble(#[from] bluer::Error),
    #[error("プリンタが見つかりません（電源・スマホ側の接続を確認）: {0}")]
    NotFound(String),
    #[error("書き込み用キャラクタリスティック 0xFF02 がありません")]
    NoWriteChar,
    #[error("接続が切れました")]
    Disconnected,
    #[error("タイムアウト: {0}")]
    Timeout(&'static str),
}
pub type Result<T> = std::result::Result<T, Error>;

/// 送り方。ログ（公式アプリ）に合わせて調整する。
#[derive(Debug, Clone, Copy)]
pub struct SendOpts {
    pub chunk: usize,
    pub chunk_delay: Duration,
    pub cmd_delay: Duration,
    pub with_response: bool,
}

impl Default for SendOpts {
    fn default() -> Self {
        Self {
            chunk: 128,
            chunk_delay: Duration::from_millis(20),
            cmd_delay: Duration::from_millis(30),
            with_response: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Found {
    pub name: Option<String>,
    pub address: String,
    pub rssi: Option<i16>,
    pub services: Vec<Uuid>,
    addr: Address,
}

impl Found {
    /// Phomemo らしいか（名前の頭・サービス）
    pub fn looks_like_phomemo(&self) -> bool {
        let n = self.name.as_deref().unwrap_or("").to_uppercase();
        self.services.contains(&SERVICE)
            || self.services.contains(&ADV_SERVICE)
            || ["Q30", "D30", "D35", "D50", "PHOMEMO"].iter().any(|p| n.starts_with(p))
    }
}

pub async fn adapter() -> Result<Adapter> {
    let s = bluer::Session::new().await?;
    let a = s.default_adapter().await?;
    a.set_powered(true).await?;
    Ok(a)
}

async fn describe(a: &Adapter, addr: Address) -> Result<Found> {
    let d = a.device(addr)?;
    Ok(Found {
        name: d.name().await?,
        address: addr.to_string(),
        rssi: d.rssi().await?,
        services: d.uuids().await?.unwrap_or_default().into_iter().collect(),
        addr,
    })
}

fn le_filter() -> DiscoveryFilter {
    DiscoveryFilter { transport: DiscoveryTransport::Le, ..Default::default() }
}

/// LE だけで `secs` 秒スキャンして、見つかったものを返す（RSSI の強い順）
pub async fn scan(secs: u64) -> Result<Vec<Found>> {
    let a = adapter().await?;
    a.set_discovery_filter(le_filter()).await?;
    let mut seen = Vec::new();
    {
        let ev = a.discover_devices().await?;
        pin_mut!(ev);
        let deadline = Instant::now() + Duration::from_secs(secs);
        while let Ok(Some(e)) = tokio::time::timeout_at(deadline, ev.next()).await {
            if let AdapterEvent::DeviceAdded(addr) = e
                && !seen.contains(&addr)
            {
                seen.push(addr);
            }
        }
    }
    let mut out = Vec::new();
    for addr in seen {
        if let Ok(f) = describe(&a, addr).await {
            out.push(f);
        }
    }
    out.sort_by_key(|f| -(f.rssi.unwrap_or(-999) as i32));
    Ok(out)
}

fn matches(f: &Found, want: Option<&str>) -> bool {
    match want {
        Some(w) => {
            let w = w.to_uppercase();
            f.address.to_uppercase() == w || f.name.as_deref().unwrap_or("").to_uppercase().starts_with(&w)
        }
        None => f.looks_like_phomemo(),
    }
}

/// `target` は MAC アドレスか名前の頭。None なら Phomemo らしい最初の 1 台。
/// LE の広告を実際に受けた（RSSI がある）ものだけを返す。
pub async fn find(target: Option<&str>, secs: u64) -> Result<Found> {
    let a = adapter().await?;
    a.set_discovery_filter(le_filter()).await?;
    let ev = a.discover_devices().await?;
    pin_mut!(ev);
    let deadline = Instant::now() + Duration::from_secs(secs);
    while let Ok(Some(e)) = tokio::time::timeout_at(deadline, ev.next()).await {
        let AdapterEvent::DeviceAdded(addr) = e else { continue };
        if let Ok(f) = describe(&a, addr).await
            && matches(&f, target)
        {
            return Ok(f);
        }
    }
    Err(Error::NotFound(target.unwrap_or("Phomemo").to_string()))
}

/// GATT の一覧の 1 行
#[derive(Debug, Clone)]
pub struct CharInfo {
    pub service: Uuid,
    pub uuid: Uuid,
    pub props: String,
}

pub struct Printer {
    dev: Device,
    write: Characteristic,
    can_write_cmd: bool,
    rx: mpsc::UnboundedReceiver<Vec<u8>>,
    chars: Vec<CharInfo>,
    /// 通知を受けるタスク。切断・Drop で止める（残すと再接続のたびに通知が重複する）
    notify_task: Option<tokio::task::JoinHandle<()>>,
    pub opts: SendOpts,
    /// 届いた通知をすべて表示する（デバッグ用）
    pub trace: bool,
}

fn is_bredr_profile_error(e: &bluer::Error) -> bool {
    let s = format!("{e:?} {e}");
    s.contains("ProfileUnavailable") || s.contains("No more profiles") || s.contains("BREDR")
}

impl Drop for Printer {
    fn drop(&mut self) {
        if let Some(t) = self.notify_task.take() {
            t.abort();
        }
    }
}

impl Printer {
    pub async fn connect(f: &Found) -> Result<Printer> {
        let a = adapter().await?;
        let mut dev = a.device(f.addr)?;
        if !dev.is_connected().await? {
            let first = timeout(Duration::from_secs(20), dev.connect())
                .await
                .map_err(|_| Error::Timeout("connect"))?;
            match first {
                Ok(()) => {}
                Err(e) if is_bredr_profile_error(&e) => {
                    // Classic 側に行った → キャッシュを消し、LE だけで見つけ直して再接続
                    log::warn!("BR/EDR で接続しようとして失敗。キャッシュを消して LE で再試行します: {e}");
                    dev.disconnect().await.ok();
                    a.remove_device(f.addr).await.ok();
                    let again = find(Some(&f.address), 15).await?;
                    dev = a.device(again.addr)?;
                    timeout(Duration::from_secs(20), dev.connect())
                        .await
                        .map_err(|_| Error::Timeout("connect"))??;
                }
                Err(e) => return Err(e.into()),
            }
        }
        // サービスの解決を待つ
        let deadline = Instant::now() + Duration::from_secs(10);
        while !dev.is_services_resolved().await? {
            if Instant::now() > deadline {
                return Err(Error::Timeout("services"));
            }
            sleep(Duration::from_millis(100)).await;
        }

        let mut chars = Vec::new();
        let mut write = None;
        let mut notify = None;
        for s in dev.services().await? {
            let su = s.uuid().await?;
            for c in s.characteristics().await? {
                let cu = c.uuid().await?;
                let fl = c.flags().await?;
                chars.push(CharInfo { service: su, uuid: cu, props: format!("{fl:?}") });
                if su == SERVICE && cu == WRITE {
                    write = Some((c.clone(), fl.write_without_response));
                }
                if su == SERVICE && cu == NOTIFY {
                    notify = Some(c);
                }
            }
        }
        let (write, can_write_cmd) = write.ok_or(Error::NoWriteChar)?;

        let (tx, rx) = mpsc::unbounded_channel();
        let mut notify_task = None;
        if let Some(n) = notify {
            let stream = n.notify().await?;
            notify_task = Some(tokio::spawn(async move {
                pin_mut!(stream);
                while let Some(v) = stream.next().await {
                    if tx.send(v).is_err() {
                        break;
                    }
                }
            }));
        } else {
            log::warn!("通知 0xFF03 がありません（状態は読めません）");
        }
        Ok(Printer { dev, write, can_write_cmd, rx, chars, notify_task, opts: SendOpts::default(), trace: false })
    }

    pub async fn disconnect(&mut self) -> Result<()> {
        if let Some(t) = self.notify_task.take() {
            t.abort();
        }
        self.dev.disconnect().await?;
        Ok(())
    }

    pub async fn is_connected(&self) -> bool {
        self.dev.is_connected().await.unwrap_or(false)
    }

    pub fn characteristics(&self) -> Vec<CharInfo> {
        self.chars.clone()
    }

    /// 1 コマンドを送る（chunk ごとに分割）
    pub async fn send(&self, data: &[u8]) -> Result<()> {
        let op = if self.opts.with_response || !self.can_write_cmd { WriteOp::Request } else { WriteOp::Command };
        let req = CharacteristicWriteRequest { op_type: op, ..Default::default() };
        for c in data.chunks(self.opts.chunk.max(1)) {
            if self.trace {
                eprintln!("→ {}{}", proto::hex(&c[..c.len().min(24)]), if c.len() > 24 { " …" } else { "" });
            }
            timeout(Duration::from_secs(5), self.write.write_ext(c, &req))
                .await
                .map_err(|_| Error::Timeout("write"))??;
            sleep(self.opts.chunk_delay).await;
        }
        Ok(())
    }

    /// `dur` の間に届いた通知を集める
    pub async fn collect(&mut self, dur: Duration) -> Vec<Vec<u8>> {
        let deadline = Instant::now() + dur;
        let mut out = Vec::new();
        while let Ok(Some(v)) = tokio::time::timeout_at(deadline, self.rx.recv()).await {
            if self.trace {
                eprintln!("← {}", proto::hex(&v));
            }
            out.push(v);
        }
        out
    }

    /// 問い合わせを送り、返ってきた通知を返す
    /// 先に届いていた通知（プリンタが自分から送ったもの）も捨てずに先頭に入れて返す
    pub async fn query(&mut self, q: Query, wait: Duration) -> Result<Vec<Vec<u8>>> {
        let mut out = self.collect(Duration::ZERO).await;
        self.send(&q.bytes()).await?;
        out.extend(self.collect(wait).await);
        Ok(out)
    }

    /// 印刷。途中で切れたら Disconnected を返す。
    pub async fn print(&mut self, job: &Job, copies: u16, progress: impl Fn(usize, usize)) -> Result<()> {
        for pre in &job.preamble {
            self.send(pre).await?;
            sleep(self.opts.cmd_delay).await;
        }
        let total = job.raster.len() * copies.max(1) as usize;
        let mut done = 0;
        for _ in 0..copies.max(1) {
            self.send(&job.header).await?;
            for c in job.raster.chunks(self.opts.chunk.max(1)) {
                if let Err(e) = self.send(c).await {
                    return Err(if self.is_connected().await { e } else { Error::Disconnected });
                }
                done += c.len();
                progress(done, total);
            }
            sleep(Duration::from_millis(100)).await;
            self.send(&job.end).await?;
            sleep(Duration::from_millis(300)).await;
        }
        Ok(())
    }
}
