//! 電子パーツの在庫（SQLite）。
//! - parts：パーツ 1 件 = ラベル 1 枚（袋 1 つ）
//! - stock_log：在庫の増減の記録
//! - settings：アプリの設定（キーと値）

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

/// 分類（回路図の記号。機構部品は H）
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Category {
    pub code: &'static str,
    pub name: &'static str,
    /// 「値」の書き方の例
    pub value_hint: &'static str,
    /// 「パッケージ」の書き方の例
    pub package_hint: &'static str,
}

const fn cat(code: &'static str, name: &'static str, value_hint: &'static str, package_hint: &'static str) -> Category {
    Category { code, name, value_hint, package_hint }
}

/// 分類の一覧（この順に表示する）。値・パッケージは KiCad の書き方にそろえる
pub const CATEGORIES: &[Category] = &[
    cat("R", "抵抗", "10k / 4.7 / 1M", "0603 / 1/4W / 2512"),
    cat("C", "コンデンサ", "100n / 10u 25V", "0603 / 1206 / 電解 φ5"),
    cat("L", "インダクタ・フェライト", "10u / 600Ω@100MHz", "0805 / 4x4"),
    cat("D", "ダイオード・LED", "1N4148 / LED 赤", "SOD-123 / 0603 / 5mm"),
    cat("Q", "トランジスタ・FET", "2N7002 / AO3401", "SOT-23 / TO-220"),
    cat("U", "IC", "NE555 / AMS1117-3.3", "SOIC-8 / SOT-223 / DIP-8"),
    cat("J", "コネクタ・ピンヘッダ", "1x4 2.54mm / USB-C", "THT / SMD"),
    cat("SW", "スイッチ", "タクト 6x6 / スライド", "THT / SMD"),
    cat("Y", "水晶・発振器", "8MHz / 32.768k", "HC-49 / 3225"),
    cat("F", "ヒューズ", "500mA / PTC 1A", "1206 / 5x20"),
    cat("K", "リレー", "5V 1c", "THT"),
    cat("M", "モジュール", "ESP32-C3 / BME280", "ボード / 2.54mm ピン"),
    cat("AE", "アンテナ", "2.4GHz / 433MHz / GPS", "u.FL / SMA / チップ 3216"),
    cat("H", "機構部品", "M3×8 / M3 L4 OD4.5 / 608ZZ", "なべ ステンレス / 真鍮 熱圧入 / 8×22×7"),
    // ここから下は回路図の記号ではない。数量は「巻・袋・本」で数え、使い切ったら −1 で 0 にする
    cat("W", "電線・ケーブル", "AWG26 赤 / USB-C 1m / ジャンパ オス-メス", "巻 / 完成品 / 10本セット"),
    cat("X", "消耗品", "はんだ φ0.8 Sn63 / フラックス / 熱収縮 φ3", "100g / 1m / 袋"),
    cat("FIL", "フィラメント", "PLA 黒 / PETG 透明 / TPU 95A", "1.75mm 1kg / 0.5kg"),
];

/// "R" → "R 抵抗"。一覧にないものはそのまま
pub fn category_label(code: &str) -> String {
    match CATEGORIES.iter().find(|c| c.code == code) {
        Some(c) => format!("{} {}", c.code, c.name),
        None => code.to_string(),
    }
}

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

/// 登録・編集で入力する項目
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PartInput {
    pub name: String,
    pub category: String,
    pub value: String,
    pub package: String,
    pub location: String,
    pub qty: i64,
    pub min_qty: i64,
    pub datasheet_url: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Part {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub value: String,
    pub package: String,
    pub location: String,
    pub qty: i64,
    pub min_qty: i64,
    pub datasheet_url: String,
    pub notes: String,
    pub archived: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl Part {
    /// 最低数量を下回っている（最低数量 0 は「設定なし」）
    pub fn is_low(&self) -> bool {
        self.min_qty > 0 && self.qty < self.min_qty
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StockLog {
    pub id: i64,
    pub part_id: i64,
    pub delta: i64,
    pub qty_after: i64,
    pub reason: String,
    /// "pc" / "phone" / "create" / "edit"
    pub source: String,
    pub at: String,
}

const SCHEMA: &str = r#"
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

/// 保管場所の一覧の 1 行
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Location {
    pub name: String,
    /// この場所のパーツの数（アーカイブ含む）
    pub count: i64,
}

const PART_COLS: &str = "id, name, category, value, package, location, qty, min_qty, datasheet_url, notes, archived, created_at, updated_at";

fn part_from(r: &Row) -> rusqlite::Result<Part> {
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

pub struct Db {
    conn: Connection,
}

impl Db {
    pub fn open(path: &std::path::Path) -> Result<Db> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Db> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Db> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(SCHEMA)?;
        let db = Db { conn };
        // 初めてだけ、いま使われている場所から一覧を作る（全部消したあとで復活しないように印を付ける）
        if db.setting("locations_seeded")?.is_none() {
            db.seed_locations()?;
            db.set_setting("locations_seeded", "1")?;
        }
        Ok(db)
    }

    /// パーツで使われている場所のうち、一覧にないものを後ろに足す
    fn seed_locations(&self) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO locations (name, sort)
             SELECT location, (SELECT COALESCE(MAX(sort), 0) FROM locations) + ROW_NUMBER() OVER (ORDER BY location)
             FROM (SELECT DISTINCT location FROM parts WHERE location <> '')",
            [],
        )?;
        Ok(())
    }

    // ---------- 保管場所の一覧 ----------

    pub fn locations(&self) -> Result<Vec<Location>> {
        let mut st = self.conn.prepare(
            "SELECT l.name, (SELECT COUNT(*) FROM parts p WHERE p.location = l.name)
             FROM locations l ORDER BY l.sort, l.name",
        )?;
        let rows = st.query_map([], |r| Ok(Location { name: r.get(0)?, count: r.get(1)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn location_names(&self) -> Result<Vec<String>> {
        Ok(self.locations()?.into_iter().map(|l| l.name).collect())
    }

    /// 末尾に足す
    pub fn location_add(&self, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::EmptyName);
        }
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO locations (name, sort) VALUES (?1, (SELECT COALESCE(MAX(sort), 0) + 1 FROM locations))",
            [name],
        )?;
        if n == 0 {
            return Err(Error::Duplicate(name.into()));
        }
        Ok(())
    }

    /// 名前を変える。その場所のパーツもまとめて書き換える。戻り値は書き換えたパーツの数
    pub fn location_rename(&mut self, old: &str, new: &str) -> Result<usize> {
        let new = new.trim();
        if new.is_empty() {
            return Err(Error::EmptyName);
        }
        if old == new {
            return Ok(0);
        }
        let tx = self.conn.transaction()?;
        let exists: bool = tx.query_row("SELECT COUNT(*) FROM locations WHERE name = ?1", [new], |r| r.get::<_, i64>(0))? > 0;
        if exists {
            return Err(Error::Duplicate(new.into()));
        }
        if tx.execute("UPDATE locations SET name = ?2 WHERE name = ?1", params![old, new])? == 0 {
            return Err(Error::NoLocation(old.into()));
        }
        let n = tx.execute(
            "UPDATE parts SET location = ?2, updated_at = strftime('%Y-%m-%d %H:%M:%S','now','localtime') WHERE location = ?1",
            params![old, new],
        )?;
        tx.commit()?;
        Ok(n)
    }

    /// 一覧から外す（パーツの場所の値はそのまま）
    pub fn location_remove(&self, name: &str) -> Result<()> {
        if self.conn.execute("DELETE FROM locations WHERE name = ?1", [name])? == 0 {
            return Err(Error::NoLocation(name.into()));
        }
        Ok(())
    }

    /// 並び順をこの順にする（入っていない名前は後ろのまま）
    pub fn locations_reorder(&mut self, names: &[String]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("UPDATE locations SET sort = sort + 100000", [])?;
        for (i, n) in names.iter().enumerate() {
            tx.execute("UPDATE locations SET sort = ?2 WHERE name = ?1", params![n, i as i64])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// 検索。空なら全件。名前・分類・値・パッケージ・場所・メモ・"#ID" に部分一致。
    pub fn list(&self, query: &str, include_archived: bool) -> Result<Vec<Part>> {
        let q = query.trim();
        let id_q: Option<i64> = q.trim_start_matches('#').parse().ok();
        let like = format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let sql = format!(
            "SELECT {PART_COLS} FROM parts
             WHERE (?1 OR archived = 0)
               AND (?2 = '' OR id = ?3
                    OR name LIKE ?4 ESCAPE '\\' OR category LIKE ?4 ESCAPE '\\'
                    OR value LIKE ?4 ESCAPE '\\' OR package LIKE ?4 ESCAPE '\\'
                    OR location LIKE ?4 ESCAPE '\\' OR notes LIKE ?4 ESCAPE '\\')
             ORDER BY category, name, id"
        );
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map(params![include_archived, q, id_q.unwrap_or(-1), like], part_from)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get(&self, id: i64) -> Result<Part> {
        self.conn
            .query_row(&format!("SELECT {PART_COLS} FROM parts WHERE id = ?1"), [id], part_from)
            .optional()?
            .ok_or(Error::NotFound(id))
    }

    pub fn create(&mut self, p: &PartInput) -> Result<Part> {
        if p.name.trim().is_empty() {
            return Err(Error::EmptyName);
        }
        let qty = p.qty.max(0);
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO parts (name, category, value, package, location, qty, min_qty, datasheet_url, notes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                p.name.trim(),
                p.category.trim(),
                p.value.trim(),
                p.package.trim(),
                p.location.trim(),
                qty,
                p.min_qty.max(0),
                p.datasheet_url.trim(),
                p.notes
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO stock_log (part_id, delta, qty_after, reason, source) VALUES (?1, ?2, ?2, '登録', 'create')",
            params![id, qty],
        )?;
        tx.commit()?;
        self.get(id)
    }

    /// 項目を書き換える。数量が変わったら記録も残す。
    pub fn update(&mut self, id: i64, p: &PartInput) -> Result<Part> {
        if p.name.trim().is_empty() {
            return Err(Error::EmptyName);
        }
        let before = self.get(id)?;
        let qty = p.qty.max(0);
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE parts SET name=?2, category=?3, value=?4, package=?5, location=?6, qty=?7, min_qty=?8,
                 datasheet_url=?9, notes=?10, updated_at=strftime('%Y-%m-%d %H:%M:%S','now','localtime')
             WHERE id=?1",
            params![
                id,
                p.name.trim(),
                p.category.trim(),
                p.value.trim(),
                p.package.trim(),
                p.location.trim(),
                qty,
                p.min_qty.max(0),
                p.datasheet_url.trim(),
                p.notes
            ],
        )?;
        if qty != before.qty {
            tx.execute(
                "INSERT INTO stock_log (part_id, delta, qty_after, reason, source) VALUES (?1, ?2, ?3, '編集', 'edit')",
                params![id, qty - before.qty, qty],
            )?;
        }
        tx.commit()?;
        self.get(id)
    }

    /// 場所だけ変える（スマホから）。一覧にない名前なら一覧の末尾にも足す。空なら「場所なし」
    pub fn set_location(&mut self, id: i64, location: &str) -> Result<Part> {
        let location = location.trim();
        self.get(id)?;
        let tx = self.conn.transaction()?;
        if !location.is_empty() {
            tx.execute(
                "INSERT OR IGNORE INTO locations (name, sort) VALUES (?1, (SELECT COALESCE(MAX(sort), 0) + 1 FROM locations))",
                [location],
            )?;
        }
        tx.execute(
            "UPDATE parts SET location = ?2, updated_at = strftime('%Y-%m-%d %H:%M:%S','now','localtime') WHERE id = ?1",
            params![id, location],
        )?;
        tx.commit()?;
        self.get(id)
    }

    /// 在庫を増減する。0 未満になるときはエラー。
    pub fn adjust(&mut self, id: i64, delta: i64, reason: &str, source: &str) -> Result<Part> {
        let before = self.get(id)?;
        let after = before.qty + delta;
        if after < 0 {
            return Err(Error::Negative { have: before.qty, delta });
        }
        if delta == 0 {
            return Ok(before);
        }
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE parts SET qty=?2, updated_at=strftime('%Y-%m-%d %H:%M:%S','now','localtime') WHERE id=?1",
            params![id, after],
        )?;
        tx.execute(
            "INSERT INTO stock_log (part_id, delta, qty_after, reason, source) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, delta, after, reason.trim(), source],
        )?;
        tx.commit()?;
        self.get(id)
    }

    /// 一覧から隠す（消さない）。戻すときは false。
    pub fn set_archived(&mut self, id: i64, archived: bool) -> Result<Part> {
        let n = self.conn.execute(
            "UPDATE parts SET archived=?2, updated_at=strftime('%Y-%m-%d %H:%M:%S','now','localtime') WHERE id=?1",
            params![id, archived],
        )?;
        if n == 0 {
            return Err(Error::NotFound(id));
        }
        self.get(id)
    }

    /// 新しい順
    pub fn logs(&self, id: i64, limit: usize) -> Result<Vec<StockLog>> {
        let mut st = self.conn.prepare(
            "SELECT id, part_id, delta, qty_after, reason, source, at FROM stock_log
             WHERE part_id = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![id, limit as i64], |r| {
            Ok(StockLog {
                id: r.get(0)?,
                part_id: r.get(1)?,
                delta: r.get(2)?,
                qty_after: r.get(3)?,
                reason: r.get(4)?,
                source: r.get(5)?,
                at: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// 入力の候補（分類・パッケージ・場所）
    pub fn distinct(&self, column: Column) -> Result<Vec<String>> {
        let col = match column {
            Column::Category => "category",
            Column::Package => "package",
            Column::Location => "location",
        };
        let mut st = self
            .conn
            .prepare(&format!("SELECT DISTINCT {col} FROM parts WHERE {col} <> '' ORDER BY {col}"))?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    // ---------- 同期（丸ごと書き出す・取り込む） ----------

    /// 全パーツ（アーカイブ含む）と全記録を ID 順で
    pub fn export_all(&self) -> Result<Snapshot> {
        let mut st = self.conn.prepare(&format!("SELECT {PART_COLS} FROM parts ORDER BY id"))?;
        let parts = st.query_map([], part_from)?.collect::<rusqlite::Result<_>>()?;
        let mut st = self
            .conn
            .prepare("SELECT id, part_id, delta, qty_after, reason, source, at FROM stock_log ORDER BY id")?;
        let logs = st
            .query_map([], |r| {
                Ok(StockLog {
                    id: r.get(0)?,
                    part_id: r.get(1)?,
                    delta: r.get(2)?,
                    qty_after: r.get(3)?,
                    reason: r.get(4)?,
                    source: r.get(5)?,
                    at: r.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Snapshot { parts, logs, locations: Some(self.location_names()?) })
    }

    /// 中身をすべて `s` に置き換える（ID・日時もそのまま）。設定は残す。
    /// 消した ID は AUTOINCREMENT の記録に残るので、この後の新規登録で再利用されない。
    pub fn replace_all(&mut self, s: &Snapshot) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM stock_log", [])?;
        tx.execute("DELETE FROM parts", [])?;
        tx.execute("DELETE FROM locations", [])?;
        for (i, n) in s.locations.iter().flatten().enumerate() {
            tx.execute("INSERT OR IGNORE INTO locations (name, sort) VALUES (?1, ?2)", params![n, i as i64])?;
        }
        for p in &s.parts {
            tx.execute(
                &format!("INSERT INTO parts ({PART_COLS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)"),
                params![
                    p.id,
                    p.name,
                    p.category,
                    p.value,
                    p.package,
                    p.location,
                    p.qty,
                    p.min_qty,
                    p.datasheet_url,
                    p.notes,
                    p.archived,
                    p.created_at,
                    p.updated_at
                ],
            )?;
        }
        for l in &s.logs {
            tx.execute(
                "INSERT INTO stock_log (id, part_id, delta, qty_after, reason, source, at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![l.id, l.part_id, l.delta, l.qty_after, l.reason, l.source, l.at],
            )?;
        }
        tx.commit()?;
        // 場所の一覧が無い古い形式のデータなら、パーツから作る
        if s.locations.is_none() {
            self.seed_locations()?;
        }
        Ok(())
    }

    /// いまの DB を 1 つのファイルに書き出す（開いたままでも安全。WAL の分も含む）
    pub fn backup_to(&self, path: &std::path::Path) -> Result<()> {
        self.conn.execute("VACUUM INTO ?1", [path.to_string_lossy()])?;
        Ok(())
    }

    /// 端末の現地時刻 "YYYYmmdd-HHMMSS"（ファイル名用）
    pub fn now_stamp(&self) -> Result<String> {
        Ok(self.conn.query_row("SELECT strftime('%Y%m%d-%H%M%S','now','localtime')", [], |r| r.get(0))?)
    }
}

/// DB の中身まるごと（同期用）
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Snapshot {
    pub parts: Vec<Part>,
    pub logs: Vec<StockLog>,
    /// 保管場所の一覧（並び順どおり）。None は一覧を持たない古いデータ
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locations: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Column {
    Category,
    Package,
    Location,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r10k() -> PartInput {
        PartInput {
            name: "抵抗".into(),
            category: "抵抗".into(),
            value: "10kΩ".into(),
            package: "1/4W".into(),
            location: "箱A-3".into(),
            qty: 100,
            min_qty: 20,
            ..Default::default()
        }
    }

    #[test]
    fn create_and_get() {
        let mut db = Db::open_in_memory().unwrap();
        let p = db.create(&r10k()).unwrap();
        assert_eq!(p.id, 1);
        assert_eq!(db.get(1).unwrap().value, "10kΩ");
        let logs = db.logs(1, 10).unwrap();
        assert_eq!(logs.len(), 1);
        assert_eq!((logs[0].delta, logs[0].source.as_str()), (100, "create"));
        assert!(matches!(db.get(99), Err(Error::NotFound(99))));
    }

    #[test]
    fn empty_name_is_error() {
        let mut db = Db::open_in_memory().unwrap();
        assert!(matches!(db.create(&PartInput::default()), Err(Error::EmptyName)));
    }

    #[test]
    fn adjust_logs_and_refuses_negative() {
        let mut db = Db::open_in_memory().unwrap();
        db.create(&r10k()).unwrap();
        let p = db.adjust(1, -85, "基板A", "phone").unwrap();
        assert_eq!(p.qty, 15);
        assert!(p.is_low());
        assert!(matches!(db.adjust(1, -16, "", "pc"), Err(Error::Negative { have: 15, delta: -16 })));
        let logs = db.logs(1, 10).unwrap();
        assert_eq!((logs[0].delta, logs[0].qty_after, logs[0].reason.as_str()), (-85, 15, "基板A"));
    }

    #[test]
    fn update_logs_qty_change_only() {
        let mut db = Db::open_in_memory().unwrap();
        db.create(&r10k()).unwrap();
        let mut i = r10k();
        i.location = "箱B".into();
        db.update(1, &i).unwrap();
        assert_eq!(db.logs(1, 10).unwrap().len(), 1);
        i.qty = 90;
        db.update(1, &i).unwrap();
        let logs = db.logs(1, 10).unwrap();
        assert_eq!((logs[0].delta, logs[0].source.as_str()), (-10, "edit"));
    }

    #[test]
    fn search_and_archive() {
        let mut db = Db::open_in_memory().unwrap();
        db.create(&r10k()).unwrap();
        db.create(&PartInput { name: "NE555".into(), package: "DIP-8".into(), ..Default::default() })
            .unwrap();
        assert_eq!(db.list("", false).unwrap().len(), 2);
        assert_eq!(db.list("dip", false).unwrap()[0].name, "NE555");
        assert_eq!(db.list("#2", false).unwrap()[0].id, 2);
        assert_eq!(db.list("10k", false).unwrap().len(), 1);
        assert_eq!(db.list("100%", false).unwrap().len(), 0);
        db.set_archived(2, true).unwrap();
        assert_eq!(db.list("", false).unwrap().len(), 1);
        assert_eq!(db.list("", true).unwrap().len(), 2);
    }

    #[test]
    fn export_replace_roundtrip_keeps_ids() {
        let mut a = Db::open_in_memory().unwrap();
        a.create(&r10k()).unwrap();
        a.create(&PartInput { name: "NE555".into(), ..Default::default() }).unwrap();
        a.adjust(1, -5, "x", "phone").unwrap();
        a.set_archived(2, true).unwrap();
        let snap = a.export_all().unwrap();
        assert_eq!((snap.parts.len(), snap.logs.len()), (2, 3));

        let mut b = Db::open_in_memory().unwrap();
        b.create(&PartInput { name: "消える".into(), ..Default::default() }).unwrap();
        b.create(&PartInput { name: "消える2".into(), ..Default::default() }).unwrap();
        b.create(&PartInput { name: "消える3".into(), ..Default::default() }).unwrap();
        b.replace_all(&snap).unwrap();
        assert_eq!(b.export_all().unwrap(), snap);
        // 置き換え前の ID（3）は再利用されない
        let p = b.create(&PartInput { name: "新".into(), ..Default::default() }).unwrap();
        assert_eq!(p.id, 4);
    }

    #[test]
    fn backup_file_opens() {
        let dir = std::env::temp_dir().join(format!("inv-backup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("b.db");
        let _ = std::fs::remove_file(&path);
        let mut db = Db::open_in_memory().unwrap();
        db.create(&r10k()).unwrap();
        db.backup_to(&path).unwrap();
        assert_eq!(Db::open(&path).unwrap().list("", true).unwrap().len(), 1);
        assert_eq!(db.now_stamp().unwrap().len(), 15);
    }

    #[test]
    fn locations_seed_add_rename_remove() {
        let mut db = Db::open_in_memory().unwrap();
        // 開いたあとに作ったパーツの場所は、自動では一覧に入らない（初回だけ）
        db.create(&PartInput { name: "a".into(), location: "箱B".into(), ..Default::default() }).unwrap();
        assert!(db.locations().unwrap().is_empty());
        db.location_add("箱A").unwrap();
        db.location_add(" 箱B ").unwrap();
        assert!(matches!(db.location_add("箱A"), Err(Error::Duplicate(_))));
        assert!(matches!(db.location_add("  "), Err(Error::EmptyName)));
        let l = db.locations().unwrap();
        assert_eq!(l, vec![Location { name: "箱A".into(), count: 0 }, Location { name: "箱B".into(), count: 1 }]);

        // 名前を変えるとパーツも変わる
        assert_eq!(db.location_rename("箱B", "引出し1").unwrap(), 1);
        assert_eq!(db.get(1).unwrap().location, "引出し1");
        assert!(matches!(db.location_rename("引出し1", "箱A"), Err(Error::Duplicate(_))));

        // 並べ替え
        db.locations_reorder(&["引出し1".into(), "箱A".into()]).unwrap();
        assert_eq!(db.locations().unwrap()[0].name, "引出し1");

        // 外してもパーツの値は残る
        db.location_remove("引出し1").unwrap();
        assert_eq!(db.get(1).unwrap().location, "引出し1");
        assert_eq!(db.locations().unwrap().len(), 1);
    }

    #[test]
    fn locations_seeded_once_from_parts() {
        let dir = std::env::temp_dir().join(format!("inv-loc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("l.db");
        let _ = std::fs::remove_file(&path);
        {
            let mut db = Db::open(&path).unwrap();
            // 印を消して「古い DB」を作る
            db.conn.execute("DELETE FROM settings", []).unwrap();
            db.create(&PartInput { name: "a".into(), location: "箱2".into(), ..Default::default() }).unwrap();
            db.create(&PartInput { name: "b".into(), location: "箱1".into(), ..Default::default() }).unwrap();
        }
        let db = Db::open(&path).unwrap();
        let names: Vec<_> = db.locations().unwrap().into_iter().map(|l| l.name).collect();
        assert_eq!(names, vec!["箱1", "箱2"]);
        db.location_remove("箱1").unwrap();
        drop(db);
        assert_eq!(Db::open(&path).unwrap().locations().unwrap().len(), 1, "消したものは戻らない");
    }

    #[test]
    fn categories_are_unique() {
        let mut codes: Vec<_> = CATEGORIES.iter().map(|c| c.code).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), CATEGORIES.len());
        assert_eq!(category_label("H"), "H 機構部品");
        assert_eq!(category_label("抵抗"), "抵抗");
    }

    #[test]
    fn settings_and_distinct() {
        let mut db = Db::open_in_memory().unwrap();
        db.create(&r10k()).unwrap();
        assert_eq!(db.distinct(Column::Location).unwrap(), vec!["箱A-3"]);
        assert_eq!(db.setting("base_url").unwrap(), None);
        db.set_setting("base_url", "http://x").unwrap();
        db.set_setting("base_url", "http://y").unwrap();
        assert_eq!(db.setting("base_url").unwrap().as_deref(), Some("http://y"));
    }

    #[test]
    fn set_location_adds_to_list() {
        let mut db = Db::open_in_memory().unwrap();
        db.location_add("箱A").unwrap();
        let p = db.create(&PartInput { name: "x".into(), location: "箱A".into(), qty: 3, ..Default::default() }).unwrap();
        let p = db.set_location(p.id, " 箱B ").unwrap();
        assert_eq!(p.location, "箱B");
        assert_eq!(p.qty, 3, "数量は変えない");
        let names: Vec<_> = db.locations().unwrap().into_iter().map(|l| l.name).collect();
        assert_eq!(names, vec!["箱A", "箱B"], "新しい場所は末尾に");
        assert_eq!(db.set_location(p.id, "").unwrap().location, "");
        assert!(matches!(db.set_location(99, "箱A"), Err(Error::NotFound(99))));
    }
}
