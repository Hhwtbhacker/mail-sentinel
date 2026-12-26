use super::*;
use r2d2::{Pool, PooledConnection};
use r2d2_sqlite::SqliteConnectionManager as Manager;

/// Cloning Database shares a bounded pool between HTTP and background workers.
#[derive(Clone)]
pub struct Database(Pool<Manager>);

impl Database {
    pub fn open() -> Result<Self> {
        let path = env("DB_PATH");
        let path = if path.is_empty() {
            "data/app.db"
        } else {
            &path
        };
        let size = match env("DB_POOL_SIZE").as_str() {
            "" => 4,
            raw => raw.parse::<u32>().context("DB_POOL_SIZE must be 1..=32")?,
        };
        anyhow::ensure!((1..=32).contains(&size), "DB_POOL_SIZE must be 1..=32");
        if path == ":memory:" {
            return Self::new(Manager::memory(), size);
        }
        if let Some(parent) = std::path::Path::new(path).parent() {
            std::fs::create_dir_all(parent)?;
        }
        Self::new(Manager::file(path), size)
    }

    fn new(manager: Manager, size: u32) -> Result<Self> {
        let manager = manager.with_init(|c| {
            c.busy_timeout(Duration::from_secs(5))?;
            c.execute_batch("PRAGMA foreign_keys=ON;")?;
            c.set_prepared_statement_cache_capacity(48);
            Ok(())
        });
        let pool = Pool::builder()
            .max_size(size)
            .min_idle(Some(1))
            .connection_timeout(Duration::from_secs(5))
            .max_lifetime(None)
            .test_on_check_out(false)
            .build(manager)?;
        let db = Self(pool);
        initialize(&*db.get()?)?;
        Ok(db)
    }

    pub fn get(&self) -> Result<PooledConnection<Manager>> {
        self.0
            .get()
            .map_err(|_| ApiError(503, "数据库繁忙，请稍后重试").into())
    }

    #[cfg(test)]
    pub fn memory() -> Result<Self> {
        Self::new(Manager::memory(), 1)
    }
}
pub(crate) fn initialize(c: &Connection) -> Result<()> {
    c.execute_batch(include_str!("schema.sql"))?;
    for (t, k, def) in [
        (
            "users",
            "body_summary_enabled",
            "INTEGER NOT NULL DEFAULT 0",
        ),
        ("reminders", "summary", "TEXT"),
    ] {
        if c.query_row(
            &format!("SELECT count(*) FROM pragma_table_info('{t}') WHERE name=?"),
            [k],
            |r| r.get::<_, i64>(0),
        )? == 0
        {
            c.execute_batch(&format!("ALTER TABLE {t} ADD COLUMN {k} {def}"))?
        }
    }
    Ok(())
}
pub(crate) fn rows(c: &Connection, sql: &str, p: impl rusqlite::Params) -> Result<Vec<V>> {
    use rusqlite::types::ValueRef::*;
    let mut stmt = c.prepare_cached(sql)?;
    let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    let mut result = vec![];
    let mut query = stmt.query(p)?;
    while let Some(r) = query.next()? {
        let mut obj = json!({});
        for (i, k) in names.iter().enumerate() {
            obj[k] = match r.get_ref(i)? {
                Integer(x) => json!(x),
                Text(x) => json!(String::from_utf8_lossy(x)),
                Real(x) => json!(x),
                _ => V::Null,
            }
        }
        result.push(obj)
    }
    Ok(result)
}
pub(crate) fn one(c: &Connection, sql: &str, p: impl rusqlite::Params) -> Result<V> {
    Ok(rows(c, sql, p)?.into_iter().next().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pooled_connections_share_schema_and_restore_after_rollback() -> Result<()> {
        let db = Database::new(Manager::memory(), 2)?;
        let mut first = db.get()?;
        let second = db.get()?;
        assert_eq!(db.0.state().connections, 2);
        assert!(db.0.try_get().is_none());
        for c in [&first, &second] {
            assert!(c.is_autocommit());
            assert_eq!(
                c.query_row("PRAGMA foreign_keys", [], |r| r.get::<_, i32>(0))?,
                1
            );
            assert_eq!(
                c.query_row("PRAGMA busy_timeout", [], |r| r.get::<_, i32>(0))?,
                5000
            );
        }
        first.execute(
            "INSERT INTO users(email,password_hash,created_at) VALUES('demo@example.org','hash',0)",
            [],
        )?;
        assert_eq!(
            second.query_row("SELECT count(*) FROM users", [], |r| r.get::<_, i64>(0))?,
            1
        );
        first.transaction()?.execute("DELETE FROM users", [])?;
        drop(first);
        let reused = db.get()?;
        assert!(reused.is_autocommit());
        assert_eq!(
            reused.query_row("SELECT count(*) FROM users", [], |r| r.get::<_, i64>(0))?,
            1
        );
        Ok(())
    }
}
