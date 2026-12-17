//! テーブルの定義と、行 ↔ 型の変換

use rusqlite::Row;

use crate::{Part, StockLog};

/// SQL の「いまの現地時刻」（`concat!` で SQL に埋め込む）
macro_rules! now_local {
    () => {
        "strftime('%Y-%m-%d %H:%M:%S','now','localtime')"
    };
}
pub(crate) use now_local;

pub(crate) const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS parts (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    name          TEXT NOT NULL,
    category      TEXT NOT NULL DEFAULT '',
    value         TEXT NOT NULL DEFAULT '',
    package       TEXT NOT NULL DEFAULT '',
    location      TEXT NOT NULL DEFAULT '',
    qty           INTEGER NOT NULL DEFAULT 0,
    min_qty       INTEGER NOT NULL DEFAULT 0,
    datasheet_url TEXT NOT NULL DEFAULT '',
    notes         TEXT NOT NULL DEFAULT '',
    archived      INTEGER NOT NULL DEFAULT 0,
    created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S','now','localtime')),
    updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S','now','localtime'))
);
CREATE TABLE IF NOT EXISTS stock_log (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    part_id   INTEGER NOT NULL REFERENCES parts(id),
    delta     INTEGER NOT NULL,
    qty_after INTEGER NOT NULL,
    reason    TEXT NOT NULL DEFAULT '',
    source    TEXT NOT NULL DEFAULT '',
    at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S','now','localtime'))
);
CREATE INDEX IF NOT EXISTS stock_log_part ON stock_log(part_id, id);
CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS locations (
    name TEXT PRIMARY KEY,
    sort INTEGER NOT NULL DEFAULT 0
);
"#;

/// [`part_from`] が読む順
pub(crate) const PART_COLS: &str =
    "id, name, category, value, package, location, qty, min_qty, datasheet_url, notes, archived, created_at, updated_at";

/// [`log_from`] が読む順
pub(crate) const LOG_COLS: &str = "id, part_id, delta, qty_after, reason, source, at";

/// 場所の一覧の末尾に足す（もうあれば何もしない）。?1 = 名前
pub(crate) const APPEND_LOCATION: &str =
    "INSERT OR IGNORE INTO locations (name, sort) VALUES (?1, (SELECT COALESCE(MAX(sort), 0) + 1 FROM locations))";

pub(crate) fn part_from(r: &Row) -> rusqlite::Result<Part> {
    Ok(Part {
        id: r.get(0)?,
        name: r.get(1)?,
        category: r.get(2)?,
        value: r.get(3)?,
        package: r.get(4)?,
        location: r.get(5)?,
        qty: r.get(6)?,
        min_qty: r.get(7)?,
        datasheet_url: r.get(8)?,
        notes: r.get(9)?,
        archived: r.get::<_, i64>(10)? != 0,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

pub(crate) fn log_from(r: &Row) -> rusqlite::Result<StockLog> {
    Ok(StockLog {
        id: r.get(0)?,
        part_id: r.get(1)?,
        delta: r.get(2)?,
        qty_after: r.get(3)?,
        reason: r.get(4)?,
        source: r.get(5)?,
        at: r.get(6)?,
    })
}
