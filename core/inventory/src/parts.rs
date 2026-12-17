//! パーツ（parts テーブル）と在庫の記録（stock_log テーブル）

use rusqlite::{OptionalExtension, params};

use crate::schema::{APPEND_LOCATION, LOG_COLS, PART_COLS, log_from, now_local, part_from};
use crate::{Column, Db, Error, Part, PartInput, Result, StockLog};

/// 名前は必須
fn require_name(p: &PartInput) -> Result<()> {
    if p.name.trim().is_empty() {
        return Err(Error::EmptyName);
    }
    Ok(())
}

/// LIKE のパターン（部分一致）。`\` `%` `_` は文字として扱う（ESCAPE '\'）
fn like_pattern(q: &str) -> String {
    format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

impl Db {
    /// 検索。空なら全件。名前・分類・値・パッケージ・場所・メモ・"#ID" に部分一致。
    pub fn list(&self, query: &str, include_archived: bool) -> Result<Vec<Part>> {
        let q = query.trim();
        let id_q: Option<i64> = q.trim_start_matches('#').parse().ok();
        let like = like_pattern(q);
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
        require_name(p)?;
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
        require_name(p)?;
        let before = self.get(id)?;
        let qty = p.qty.max(0);
        let tx = self.conn.transaction()?;
        tx.execute(
            concat!(
                "UPDATE parts SET name=?2, category=?3, value=?4, package=?5, location=?6, qty=?7, min_qty=?8,
                 datasheet_url=?9, notes=?10, updated_at=",
                now_local!(),
                " WHERE id=?1"
            ),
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
            tx.execute(APPEND_LOCATION, [location])?;
        }
        tx.execute(
            concat!("UPDATE parts SET location = ?2, updated_at = ", now_local!(), " WHERE id = ?1"),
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
        tx.execute(concat!("UPDATE parts SET qty=?2, updated_at=", now_local!(), " WHERE id=?1"), params![id, after])?;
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
            concat!("UPDATE parts SET archived=?2, updated_at=", now_local!(), " WHERE id=?1"),
            params![id, archived],
        )?;
        if n == 0 {
            return Err(Error::NotFound(id));
        }
        self.get(id)
    }

    /// 新しい順
    pub fn logs(&self, id: i64, limit: usize) -> Result<Vec<StockLog>> {
        let mut st = self
            .conn
            .prepare(&format!("SELECT {LOG_COLS} FROM stock_log WHERE part_id = ?1 ORDER BY id DESC LIMIT ?2"))?;
        let rows = st.query_map(params![id, limit as i64], log_from)?;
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
}
