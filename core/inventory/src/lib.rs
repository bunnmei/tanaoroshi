//! 電子パーツの在庫（SQLite）。
//! - parts：パーツ 1 件 = ラベル 1 枚（袋 1 つ）
//! - stock_log：在庫の増減の記録
//! - settings：アプリの設定（キーと値）
//! - locations：保管場所の一覧（並び順つき）
//!
//! モジュール（公開するものはすべてここから再エクスポートする）
//! - category：分類の一覧
//! - model：データの型
//! - schema：テーブル定義と行の変換（内部）
//! - db：開く・初期化・バックアップ
//! - parts / locations / settings / snapshot：`Db` の操作をテーブル・用途ごとに

mod category;
mod db;
mod locations;
mod model;
mod parts;
mod schema;
mod settings;
mod snapshot;

pub use category::{CATEGORIES, Category, category_label};
pub use db::Db;
pub use model::{Column, Location, Part, PartInput, Snapshot, StockLog};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("DB: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("パーツ #{0} がありません")]
    NotFound(i64),
    #[error("在庫が足りません（いま {have}、{delta} はできません）")]
    Negative { have: i64, delta: i64 },
    #[error("名前を入れてください")]
    EmptyName,
    #[error("「{0}」はもう一覧にあります")]
    Duplicate(String),
    #[error("「{0}」は一覧にありません")]
    NoLocation(String),
}
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests;
