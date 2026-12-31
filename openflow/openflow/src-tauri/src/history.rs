use rusqlite::{params, Connection};
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
pub struct HistoryItem {
    pub id: String,
    pub created_at: String,
    pub text: String,
    pub raw_text: String,
    pub language: String,
    pub duration_ms: i64,
}

pub struct History {
    conn: Mutex<Connection>,
}

impl History {
    pub fn open(dir: &Path) -> anyhow::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let conn = Connection::open(dir.join("history.sqlite"))?;
        conn.execute_batch(
            "PRAGMA secure_delete = ON;
             CREATE TABLE IF NOT EXISTS dictations (
                id TEXT PRIMARY KEY,
                created_at TEXT NOT NULL,
                text TEXT NOT NULL,
                raw_text TEXT NOT NULL,
                language TEXT NOT NULL,
                duration_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_dictations_created ON dictations(created_at DESC);",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn insert(&self, item: &HistoryItem) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO dictations (id, created_at, text, raw_text, language, duration_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                item.id,
                item.created_at,
                item.text,
                item.raw_text,
                item.language,
                item.duration_ms
            ],
        )?;
        Ok(())
    }

    pub fn list(&self, query: &str, limit: usize) -> anyhow::Result<Vec<HistoryItem>> {
        let conn = self.conn.lock().unwrap();
        let mut items = Vec::new();
        if query.trim().is_empty() {
            let mut stmt = conn.prepare(
                "SELECT id, created_at, text, raw_text, language, duration_ms
                 FROM dictations ORDER BY created_at DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit as i64], row_to_item)?;
            for r in rows {
                items.push(r?);
            }
        } else {
            let like = format!("%{}%", query.trim());
            let mut stmt = conn.prepare(
                "SELECT id, created_at, text, raw_text, language, duration_ms
                 FROM dictations WHERE text LIKE ?1 OR raw_text LIKE ?1
                 ORDER BY created_at DESC LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![like, limit as i64], row_to_item)?;
            for r in rows {
                items.push(r?);
            }
        }
        Ok(items)
    }

    pub fn delete(&self, id: &str) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM dictations WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear(&self) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM dictations", [])?;
        Ok(())
    }
}

fn row_to_item(row: &rusqlite::Row) -> rusqlite::Result<HistoryItem> {
    Ok(HistoryItem {
        id: row.get(0)?,
        created_at: row.get(1)?,
        text: row.get(2)?,
        raw_text: row.get(3)?,
        language: row.get(4)?,
        duration_ms: row.get(5)?,
    })
}
