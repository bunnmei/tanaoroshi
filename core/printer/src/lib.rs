//! Phomemo Q30（D30 系）の BLE 通信。
//! - `proto`：バイト列と画像変換（BLE に依存しない・単体テストあり）
//! - `ble`：接続・送信・通知（Linux は BlueZ、Windows・macOS は btleplug）

pub mod ble;
pub mod proto;

pub use ble::{Found, Printer, SendOpts};
pub use proto::{Bitmap, Media, Notify, Query, Rotate};
