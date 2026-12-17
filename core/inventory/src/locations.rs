//! 保管場所の一覧（locations テーブル）

use rusqlite::params;

use crate::schema::{APPEND_LOCATION, now_local};
use crate::{Db, Error, Location, Result};

impl Db {
    /// パーツで使われている場所のうち、一覧にないものを後ろに足す
    pub(crate) fn seed_locations(&self) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO locations (name, sort)
             SELECT location, (SELECT COALESCE(MAX(sort), 0) FROM locations) + ROW_NUMBER() OVER (ORDER BY location)
             FROM (SELECT DISTINCT location FROM parts WHERE location <> '')",
            [],
        )?;
        Ok(())
    }

    pub fn locations(&self) -> Result<Vec<Location>> {
        let mut st = self.conn.prepare(
            "SELECT l.name, (SELECT COUNT(*) FROM parts p WHERE p.location = l.name)
             FROM locations l ORDER BY l.sort, l.name",
        )?;
        let rows = st.query_map([], |r| Ok(Location { name: r.get(0)?, count: r.get(1)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// 並び順どおりの名前だけ
    pub(crate) fn location_names(&self) -> Result<Vec<String>> {
        Ok(self.locations()?.into_iter().map(|l| l.name).collect())
    }

    /// 末尾に足す
    pub fn location_add(&self, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::EmptyName);
        }
        if self.conn.execute(APPEND_LOCATION, [name])? == 0 {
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
            concat!("UPDATE parts SET location = ?2, updated_at = ", now_local!(), " WHERE location = ?1"),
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
}
