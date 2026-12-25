use crate::error::{Failure, Result};
use crate::model::{Download, Kind, Language, Segment, Settings, Status};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::path::{Path, PathBuf};

pub(crate) struct Db {
    conn: Connection,
}

const SCHEMA_V1: &str = "
CREATE TABLE downloads (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    url TEXT NOT NULL,
    file_name TEXT NOT NULL,
    named INTEGER NOT NULL DEFAULT 0,
    dir TEXT NOT NULL,
    total INTEGER,
    downloaded INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL,
    error TEXT,
    resumable INTEGER NOT NULL DEFAULT 0,
    prepared INTEGER NOT NULL DEFAULT 0,
    connections INTEGER NOT NULL,
    etag TEXT,
    last_modified TEXT,
    created_at INTEGER NOT NULL,
    completed_at INTEGER
);
CREATE TABLE segments (
    download_id INTEGER NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
    start INTEGER NOT NULL,
    current INTEGER NOT NULL,
    end INTEGER NOT NULL,
    PRIMARY KEY (download_id, start)
) WITHOUT ROWID;
CREATE TABLE settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    dir TEXT NOT NULL,
    connections INTEGER NOT NULL,
    max_active INTEGER NOT NULL,
    speed_limit INTEGER NOT NULL
);
PRAGMA user_version = 1;
";

const SCHEMA_V2: &str = "
ALTER TABLE downloads ADD COLUMN referrer TEXT;
ALTER TABLE downloads ADD COLUMN user_agent TEXT;
ALTER TABLE downloads ADD COLUMN needs_cookies INTEGER NOT NULL DEFAULT 0;
PRAGMA user_version = 2;
";

const SCHEMA_V3: &str = "
ALTER TABLE downloads ADD COLUMN kind TEXT NOT NULL DEFAULT 'file';
ALTER TABLE downloads ADD COLUMN height INTEGER;
ALTER TABLE downloads ADD COLUMN parts_done INTEGER NOT NULL DEFAULT 0;
ALTER TABLE downloads ADD COLUMN parts_total INTEGER NOT NULL DEFAULT 0;
PRAGMA user_version = 3;
";

const SCHEMA_V4: &str = "
ALTER TABLE settings ADD COLUMN language TEXT NOT NULL DEFAULT 'auto';
PRAGMA user_version = 4;
";

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let mut conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for schema in [SCHEMA_V1, SCHEMA_V2, SCHEMA_V3, SCHEMA_V4].iter().skip(version as usize) {
            let tx = conn.transaction()?;
            tx.execute_batch(schema)?;
            tx.commit()?;
        }
        // Unduhan yang terputus karena aplikasi tertutup kembali ke antrean.
        conn.execute("UPDATE downloads SET status='queued' WHERE status='downloading'", [])?;
        Ok(Self { conn })
    }

    pub fn insert(&mut self, d: &mut Download) -> Result<()> {
        self.conn.execute(
            "INSERT INTO downloads (url, file_name, dir, status, connections, created_at, named, referrer, user_agent, needs_cookies, kind, height)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                d.url, d.file_name, d.dir.to_string_lossy(), d.status.as_str(), d.connections,
                d.created_at, d.named, d.referrer, d.user_agent, d.needs_cookies, d.kind.as_str(), d.height
            ],
        )?;
        d.id = self.conn.last_insert_rowid();
        Ok(())
    }

    pub fn save(&mut self, d: &Download) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE downloads SET file_name=?2, total=?3, downloaded=?4, status=?5, error=?6,
             resumable=?7, prepared=?8, etag=?9, last_modified=?10, completed_at=?11, named=?12,
             referrer=?13, user_agent=?14, needs_cookies=?15, parts_done=?16, parts_total=?17 WHERE id=?1",
            params![
                d.id, d.file_name, d.total, d.downloaded, d.status.as_str(), d.error.as_ref().map(Failure::to_stored),
                d.resumable, d.prepared, d.etag, d.last_modified, d.completed_at, d.named,
                d.referrer, d.user_agent, d.needs_cookies, d.parts_done, d.parts_total
            ],
        )?;
        write_segments(&tx, d.id, &d.segments)?;
        tx.commit()?;
        Ok(())
    }

    pub fn save_progress(&mut self, id: i64, downloaded: u64, segments: &[Segment]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("UPDATE downloads SET downloaded=?2 WHERE id=?1", params![id, downloaded])?;
        write_segments(&tx, id, segments)?;
        tx.commit()?;
        Ok(())
    }

    pub fn get(&self, id: i64) -> Result<Option<Download>> {
        let found = self
            .conn
            .query_row("SELECT * FROM downloads WHERE id=?1", [id], read_download)
            .optional()?;
        found.map(|d| self.with_segments(d)).transpose()
    }

    pub fn list(&self) -> Result<Vec<Download>> {
        let mut statement = self.conn.prepare("SELECT * FROM downloads ORDER BY id DESC")?;
        let rows = statement.query_map([], read_download)?.collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter().map(|d| self.with_segments(d)).collect()
    }

    pub fn next_queued(&self) -> Result<Option<Download>> {
        let id = self
            .conn
            .query_row("SELECT id FROM downloads WHERE status='queued' ORDER BY id LIMIT 1", [], |r| r.get(0))
            .optional()?;
        id.map_or(Ok(None), |id| self.get(id))
    }

    pub fn unfinished(&self, url: &str, height: Option<u32>) -> Result<Option<Download>> {
        let id = self
            .conn
            .query_row(
                "SELECT id FROM downloads WHERE url=?1 AND height IS ?2 AND status<>'completed' ORDER BY id DESC LIMIT 1",
                params![url, height],
                |r| r.get(0),
            )
            .optional()?;
        id.map_or(Ok(None), |id| self.get(id))
    }

    pub fn delete(&mut self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM downloads WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn settings(&self) -> Result<Option<Settings>> {
        Ok(self
            .conn
            .query_row("SELECT dir, connections, max_active, speed_limit, language FROM settings", [], |r| {
                Ok(Settings {
                    dir: PathBuf::from(r.get::<_, String>(0)?),
                    connections: r.get(1)?,
                    max_active: r.get(2)?,
                    speed_limit: r.get(3)?,
                    language: Language::parse(&r.get::<_, String>(4)?),
                })
            })
            .optional()?)
    }

    pub fn save_settings(&mut self, s: &Settings) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO settings (id, dir, connections, max_active, speed_limit, language)
             VALUES (1, ?1, ?2, ?3, ?4, ?5)",
            params![s.dir.to_string_lossy(), s.connections, s.max_active, s.speed_limit, s.language.as_str()],
        )?;
        Ok(())
    }

    fn with_segments(&self, mut d: Download) -> Result<Download> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT start, current, end FROM segments WHERE download_id=?1 ORDER BY start")?;
        d.segments = statement
            .query_map([d.id], |r| {
                Ok(Segment { start: r.get(0)?, current: r.get(1)?, end: r.get(2)? })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(d)
    }
}

fn write_segments(conn: &Connection, id: i64, segments: &[Segment]) -> Result<()> {
    conn.execute("DELETE FROM segments WHERE download_id=?1", [id])?;
    let mut statement =
        conn.prepare_cached("INSERT INTO segments (download_id, start, current, end) VALUES (?1, ?2, ?3, ?4)")?;
    for s in segments {
        statement.execute(params![id, s.start, s.current, s.end])?;
    }
    Ok(())
}

fn read_download(r: &Row) -> rusqlite::Result<Download> {
    Ok(Download {
        id: r.get("id")?,
        url: r.get("url")?,
        file_name: r.get("file_name")?,
        dir: PathBuf::from(r.get::<_, String>("dir")?),
        total: r.get("total")?,
        downloaded: r.get("downloaded")?,
        status: Status::parse(&r.get::<_, String>("status")?),
        error: r.get::<_, Option<String>>("error")?.map(Failure::from_stored),
        resumable: r.get("resumable")?,
        prepared: r.get("prepared")?,
        named: r.get("named")?,
        referrer: r.get("referrer")?,
        user_agent: r.get("user_agent")?,
        needs_cookies: r.get("needs_cookies")?,
        kind: Kind::parse(&r.get::<_, String>("kind")?),
        height: r.get("height")?,
        parts_done: r.get("parts_done")?,
        parts_total: r.get("parts_total")?,
        connections: r.get("connections")?,
        etag: r.get("etag")?,
        last_modified: r.get("last_modified")?,
        created_at: r.get("created_at")?,
        completed_at: r.get("completed_at")?,
        segments: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_a_0_1_0_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.db");
        let old = Connection::open(&path).unwrap();
        for schema in [SCHEMA_V1, SCHEMA_V2, SCHEMA_V3] {
            old.execute_batch(schema).unwrap();
        }
        old.execute_batch(
            "INSERT INTO settings VALUES (1, '/unduhan', 4, 2, 100);
             INSERT INTO downloads (url, file_name, dir, status, error, connections, created_at)
             VALUES ('http://a/b', 'b', '/unduhan', 'failed', 'Server menjawab HTTP 404', 4, 0);",
        )
        .unwrap();
        drop(old);

        let mut db = Db::open(&path).unwrap();
        let mut settings = db.settings().unwrap().unwrap();
        assert_eq!((settings.connections, settings.language), (4, Language::Auto));
        let old_error = Failure::new("other", Some("Server menjawab HTTP 404".into()));
        assert_eq!(db.list().unwrap()[0].error, Some(old_error));
        settings.language = Language::En;
        db.save_settings(&settings).unwrap();
        assert_eq!(db.settings().unwrap(), Some(settings));
    }
}
