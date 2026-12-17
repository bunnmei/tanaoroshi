//! 同期用：DB の中身を丸ごと書き出す・取り込む

use rusqlite::params;

use crate::schema::{LOG_COLS, PART_COLS, log_from, part_from};
use crate::{Db, Result, Snapshot};

impl Db {
    /// 全パーツ（アーカイブ含む）と全記録を ID 順で
    pub fn export_all(&self) -> Result<Snapshot> {
        let mut st = self.conn.prepare(&format!("SELECT {PART_COLS} FROM parts ORDER BY id"))?;
        let parts = st.query_map([], part_from)?.collect::<rusqlite::Result<_>>()?;
        let mut st = self.conn.prepare(&format!("SELECT {LOG_COLS} FROM stock_log ORDER BY id"))?;
        let logs = st.query_map([], log_from)?.collect::<rusqlite::Result<_>>()?;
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
        let insert_part = format!("INSERT INTO parts ({PART_COLS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)");
        for p in &s.parts {
            tx.execute(
                &insert_part,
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
        let insert_log = format!("INSERT INTO stock_log ({LOG_COLS}) VALUES (?1,?2,?3,?4,?5,?6,?7)");
        for l in &s.logs {
            tx.execute(&insert_log, params![l.id, l.part_id, l.delta, l.qty_after, l.reason, l.source, l.at])?;
        }
        tx.commit()?;
        // 場所の一覧が無い古い形式のデータなら、パーツから作る
        if s.locations.is_none() {
            self.seed_locations()?;
        }
        Ok(())
    }
}
