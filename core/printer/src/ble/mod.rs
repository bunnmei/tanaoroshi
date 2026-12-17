//! Q30 との BLE 通信。OS ごとの接続部分（imp）と、共通の送り方・印刷の手順に分ける。
//! - Linux：BlueZ（bluer）。BR/EDR に行ってしまう問題の対策入り（bluez.rs）
//! - Windows・macOS：btleplug（WinRT・CoreBluetooth）（btle.rs）
//!
//! `address` は Linux・Windows では MAC アドレス、macOS では OS が振る ID（UUID）。
//! macOS は MAC を教えてくれないため。どちらも設定の「プリンタ」に保存してそのまま使える。

use crate::proto::{self, Job, Query};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, timeout};
use uuid::Uuid;

#[cfg(all(target_os = "linux", not(feature = "btleplug")))]
#[path = "bluez.rs"]
mod imp;
#[cfg(any(not(target_os = "linux"), feature = "btleplug"))]
#[path = "btle.rs"]
mod imp;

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
    Ble(String),
    #[error("Bluetooth のアダプタがありません（オンになっているか確認）")]
    NoAdapter,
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
    dev: imp::DevRef,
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

/// `want` は アドレス（MAC か macOS の ID）か名前の頭。None なら Phomemo らしいもの
fn matches(f: &Found, want: Option<&str>) -> bool {
    match want {
        Some(w) => {
            let w = w.to_uppercase();
            f.address.to_uppercase() == w || f.name.as_deref().unwrap_or("").to_uppercase().starts_with(&w)
        }
        None => f.looks_like_phomemo(),
    }
}

/// LE だけで `secs` 秒スキャンして、見つかったものを返す（RSSI の強い順）
pub async fn scan(secs: u64) -> Result<Vec<Found>> {
    let mut out = imp::scan(secs).await?;
    out.sort_by_key(|f| -(f.rssi.unwrap_or(-999) as i32));
    Ok(out)
}

/// `target` は アドレスか名前の頭。None なら Phomemo らしい最初の 1 台。
/// LE の広告を実際に受けたものだけを返す。
pub async fn find(target: Option<&str>, secs: u64) -> Result<Found> {
    imp::find(target, secs).await
}

/// GATT の一覧の 1 行
#[derive(Debug, Clone)]
pub struct CharInfo {
    pub service: Uuid,
    pub uuid: Uuid,
    pub props: String,
}

pub struct Printer {
    conn: imp::Conn,
    rx: mpsc::UnboundedReceiver<Vec<u8>>,
    chars: Vec<CharInfo>,
    pub opts: SendOpts,
    /// 届いた通知をすべて表示する（デバッグ用）
    pub trace: bool,
}

impl Printer {
    pub async fn connect(f: &Found) -> Result<Printer> {
        let (conn, chars, rx) = imp::Conn::connect(f).await?;
        Ok(Printer { conn, rx, chars, opts: SendOpts::default(), trace: false })
    }

    pub async fn disconnect(&mut self) -> Result<()> {
        self.conn.disconnect().await
    }

    pub async fn is_connected(&self) -> bool {
        self.conn.is_connected().await
    }

    pub fn characteristics(&self) -> Vec<CharInfo> {
        self.chars.clone()
    }

    /// 1 コマンドを送る（chunk ごとに分割）
    pub async fn send(&self, data: &[u8]) -> Result<()> {
        let with_response = self.opts.with_response || !self.conn.can_write_cmd();
        for c in data.chunks(self.opts.chunk.max(1)) {
            if self.trace {
                eprintln!("→ {}{}", proto::hex(&c[..c.len().min(24)]), if c.len() > 24 { " …" } else { "" });
            }
            timeout(Duration::from_secs(5), self.conn.write(c, with_response))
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
