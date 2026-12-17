//! Linux：BlueZ（bluer）で Q30 と通信する。
//!
//! 注意：Q30 は LE 広告のほかに Classic（SPP）でも見える。BlueZ が Classic の情報を持っていると
//! `Device1.Connect` が BR/EDR に行き「No more profiles to connect to」で失敗する。
//! そのためスキャンは必ず LE だけにし、BR/EDR で失敗したらキャッシュを消して LE で再試行する。

use super::{CharInfo, Error, Found, NOTIFY, Result, SERVICE, WRITE, matches};
use bluer::gatt::WriteOp;
use bluer::gatt::remote::{Characteristic, CharacteristicWriteRequest};
use bluer::{Adapter, AdapterEvent, Address, Device, DiscoveryFilter, DiscoveryTransport};
use futures::{StreamExt, pin_mut};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, timeout};

pub(super) type DevRef = Address;

impl From<bluer::Error> for Error {
    fn from(e: bluer::Error) -> Self {
        Error::Ble(e.to_string())
    }
}

async fn adapter() -> Result<Adapter> {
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
        dev: addr,
    })
}

fn le_filter() -> DiscoveryFilter {
    DiscoveryFilter { transport: DiscoveryTransport::Le, ..Default::default() }
}

pub(super) async fn scan(secs: u64) -> Result<Vec<Found>> {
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
    Ok(out)
}

pub(super) async fn find(target: Option<&str>, secs: u64) -> Result<Found> {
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

fn is_bredr_profile_error(e: &bluer::Error) -> bool {
    let s = format!("{e:?} {e}");
    s.contains("ProfileUnavailable") || s.contains("No more profiles") || s.contains("BREDR")
}

pub(super) struct Conn {
    dev: Device,
    write: Characteristic,
    can_write_cmd: bool,
    /// 通知を受けるタスク。切断・Drop で止める（残すと再接続のたびに通知が重複する）
    notify_task: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for Conn {
    fn drop(&mut self) {
        if let Some(t) = self.notify_task.take() {
            t.abort();
        }
    }
}

impl Conn {
    pub(super) async fn connect(f: &Found) -> Result<(Conn, Vec<CharInfo>, mpsc::UnboundedReceiver<Vec<u8>>)> {
        let a = adapter().await?;
        let mut dev = a.device(f.dev)?;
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
                    a.remove_device(f.dev).await.ok();
                    let again = find(Some(&f.address), 15).await?;
                    dev = a.device(again.dev)?;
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
        Ok((Conn { dev, write, can_write_cmd, notify_task }, chars, rx))
    }

    pub(super) fn can_write_cmd(&self) -> bool {
        self.can_write_cmd
    }

    pub(super) async fn write(&self, chunk: &[u8], with_response: bool) -> Result<()> {
        let op = if with_response { WriteOp::Request } else { WriteOp::Command };
        let req = CharacteristicWriteRequest { op_type: op, ..Default::default() };
        self.write.write_ext(chunk, &req).await?;
        Ok(())
    }

    pub(super) async fn disconnect(&mut self) -> Result<()> {
        if let Some(t) = self.notify_task.take() {
            t.abort();
        }
        self.dev.disconnect().await?;
        Ok(())
    }

    pub(super) async fn is_connected(&self) -> bool {
        self.dev.is_connected().await.unwrap_or(false)
    }
}
