//! Windows・macOS：btleplug（WinRT・CoreBluetooth）で Q30 と通信する。
//! Linux でも `--features btleplug` でこちらを使える（動作の比べ用）。
//!
//! - Windows：アドレスは MAC。ペアリングは不要（BLE の GATT にそのままつなぐ）
//! - macOS：アドレスは OS が振る ID（UUID）。初回に Bluetooth の許可が出る（Info.plist の
//!   NSBluetoothAlwaysUsageDescription が要る）

use super::{CharInfo, Error, Found, NOTIFY, Result, SERVICE, WRITE, matches};
use btleplug::api::{Central, CentralEvent, CharPropFlags, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType};
use btleplug::platform::{Adapter, Manager, Peripheral, PeripheralId};
use futures::StreamExt;
use std::time::Duration;
use tokio::sync::{OnceCell, mpsc};
use tokio::time::{Instant, timeout};

pub(super) type DevRef = Peripheral;

impl From<btleplug::Error> for Error {
    fn from(e: btleplug::Error) -> Self {
        Error::Ble(e.to_string())
    }
}

/// アダプタは 1 つを使い回す（作り直すと、見つけた機器の情報が別物になる OS がある）
static ADAPTER: OnceCell<Adapter> = OnceCell::const_new();

async fn adapter() -> Result<&'static Adapter> {
    ADAPTER
        .get_or_try_init(|| async {
            let m = Manager::new().await?;
            m.adapters().await?.into_iter().next().ok_or(Error::NoAdapter)
        })
        .await
}

/// 広告の情報から Found を作る。まだ情報が無ければ None
async fn describe(p: &Peripheral) -> Option<Found> {
    let props = p.properties().await.ok()??;
    Some(Found {
        name: props.local_name.or(props.advertisement_name),
        address: p.id().to_string(),
        rssi: props.rssi,
        services: props.services,
        dev: p.clone(),
    })
}

/// 広告を受けた・情報が増えた知らせなら、その機器の ID
fn event_id(e: CentralEvent) -> Option<PeripheralId> {
    match e {
        CentralEvent::DeviceDiscovered(id) | CentralEvent::DeviceUpdated(id) => Some(id),
        CentralEvent::ServicesAdvertisement { id, .. }
        | CentralEvent::ServiceDataAdvertisement { id, .. }
        | CentralEvent::ManufacturerDataAdvertisement { id, .. }
        | CentralEvent::RssiUpdate { id, .. } => Some(id),
        _ => None,
    }
}

pub(super) async fn scan(secs: u64) -> Result<Vec<Found>> {
    let a = adapter().await?;
    let mut ev = a.events().await?;
    a.start_scan(ScanFilter::default()).await?;
    // スキャン中に知らせのあった機器だけ（前に見つけただけの古い機器は出さない）。
    // RSSI は OS によっては入らないので、それでは判断しない
    let mut seen = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(secs);
    while let Ok(Some(e)) = tokio::time::timeout_at(deadline, ev.next()).await {
        if let Some(id) = event_id(e)
            && !seen.contains(&id)
        {
            seen.push(id);
        }
    }
    a.stop_scan().await.ok();
    let mut out = Vec::new();
    for id in seen {
        if let Ok(p) = a.peripheral(&id).await
            && let Some(f) = describe(&p).await
        {
            out.push(f);
        }
    }
    Ok(out)
}

pub(super) async fn find(target: Option<&str>, secs: u64) -> Result<Found> {
    let a = adapter().await?;
    let mut ev = a.events().await?;
    a.start_scan(ScanFilter::default()).await?;
    let deadline = Instant::now() + Duration::from_secs(secs);
    let mut hit = None;
    // 名前は後から届く広告に入っていることがあるので、更新のたびに見る
    while let Ok(Some(e)) = tokio::time::timeout_at(deadline, ev.next()).await {
        let Some(id) = event_id(e) else { continue };
        let Ok(p) = a.peripheral(&id).await else { continue };
        if let Some(f) = describe(&p).await
            && matches(&f, target)
        {
            hit = Some(f);
            break;
        }
    }
    a.stop_scan().await.ok();
    hit.ok_or_else(|| Error::NotFound(target.unwrap_or("Phomemo").to_string()))
}

pub(super) struct Conn {
    p: Peripheral,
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
        let p = f.dev.clone();
        if !p.is_connected().await.unwrap_or(false) {
            timeout(Duration::from_secs(20), p.connect())
                .await
                .map_err(|_| Error::Timeout("connect"))??;
        }
        timeout(Duration::from_secs(10), p.discover_services())
            .await
            .map_err(|_| Error::Timeout("services"))??;

        let mut chars = Vec::new();
        let mut write = None;
        let mut notify = None;
        for c in p.characteristics() {
            chars.push(CharInfo { service: c.service_uuid, uuid: c.uuid, props: format!("{:?}", c.properties) });
            if c.service_uuid == SERVICE && c.uuid == WRITE {
                write = Some((c.clone(), c.properties.contains(CharPropFlags::WRITE_WITHOUT_RESPONSE)));
            }
            if c.service_uuid == SERVICE && c.uuid == NOTIFY {
                notify = Some(c);
            }
        }
        let (write, can_write_cmd) = write.ok_or(Error::NoWriteChar)?;

        let (tx, rx) = mpsc::unbounded_channel();
        let mut notify_task = None;
        if let Some(n) = notify {
            p.subscribe(&n).await?;
            let mut stream = p.notifications().await?;
            notify_task = Some(tokio::spawn(async move {
                while let Some(v) = stream.next().await {
                    if v.uuid == NOTIFY && tx.send(v.value).is_err() {
                        break;
                    }
                }
            }));
        } else {
            log::warn!("通知 0xFF03 がありません（状態は読めません）");
        }
        Ok((Conn { p, write, can_write_cmd, notify_task }, chars, rx))
    }

    pub(super) fn can_write_cmd(&self) -> bool {
        self.can_write_cmd
    }

    pub(super) async fn write(&self, chunk: &[u8], with_response: bool) -> Result<()> {
        let t = if with_response { WriteType::WithResponse } else { WriteType::WithoutResponse };
        self.p.write(&self.write, chunk, t).await?;
        Ok(())
    }

    pub(super) async fn disconnect(&mut self) -> Result<()> {
        if let Some(t) = self.notify_task.take() {
            t.abort();
        }
        self.p.disconnect().await?;
        Ok(())
    }

    pub(super) async fn is_connected(&self) -> bool {
        self.p.is_connected().await.unwrap_or(false)
    }
}
