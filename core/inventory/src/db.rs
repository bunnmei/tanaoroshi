//! DB を開く・初期化する・ファイルに書き出す

use rusqlite::Connection;

use crate::Result;
use crate::schema::SCHEMA;

pub struct Db {
    pub(crate) conn: Connection,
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
