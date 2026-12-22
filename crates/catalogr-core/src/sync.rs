//! What keeping libraries on several computers the same needs from a library: its settings, the log
//! in pieces, and the files the records point to.
use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use crate::{Library, Logged};

impl Library {
    /// Something this computer remembers for itself. Settings are never sent anywhere.
    pub fn setting(&self, name: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT value FROM setting WHERE name = ?1", [name], |r| r.get(0)).optional()?)
    }

    pub fn set_setting(&self, name: &str, value: Option<&str>) -> Result<()> {
        match value {
            Some(value) => self.db.execute("INSERT INTO setting VALUES (?1, ?2) ON CONFLICT (name) DO UPDATE SET value = ?2", params![name, value])?,
            None => self.db.execute("DELETE FROM setting WHERE name = ?1", [name])?,
        };
        Ok(())
    }

    /// The position of the newest change in the log.
    pub fn last_change(&self) -> Result<i64> {
        Ok(self.db.query_row("SELECT coalesce(max(number), 0) FROM change", [], |r| r.get(0))?)
    }

    /// Says what the change at a position is, to tell whether a log is still the one it was. There is
    /// nothing at 0.
    pub fn mark(&self, number: i64) -> Result<Option<String>> {
        let mut query = self.db.prepare_cached("SELECT time || ' ' || device || ' ' || tbl || ' ' || row || ' ' || field FROM change WHERE number = ?1")?;
        Ok(query.query_row([number], |r| r.get(0)).optional()?)
    }

    /// Up to `limit` changes after a position, and the position the last of them is at.
    pub fn changes_after(&self, number: i64, limit: usize) -> Result<(Vec<Logged>, i64)> {
        let mut query = self.db.prepare_cached("SELECT number, tbl, row, field, value, time, device FROM change WHERE number > ?1 ORDER BY number LIMIT ?2")?;
        let (mut changes, mut last) = (vec![], number);
        let mut rows = query.query(params![number, i64::try_from(limit).unwrap_or(i64::MAX)])?;
        while let Some(r) = rows.next()? {
            last = r.get(0)?;
            let change = crate::Change { table: r.get(1)?, row: r.get(2)?, field: r.get(3)?, value: serde_json::from_str(&r.get::<_, String>(4)?)? };
            changes.push(Logged { change, time: r.get(5)?, device: r.get(6)? });
        }
        Ok((changes, last))
    }

    /// The hashes of every picture a drive has or had, since undo can bring an old one back.
    pub fn picture_hashes(&self) -> Result<Vec<String>> {
        let mut query = self.db.prepare_cached("SELECT DISTINCT value FROM change WHERE tbl = 'drive' AND field = 'picture'")?;
        let values = query.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        let hashes = values.iter().filter_map(|value| serde_json::from_str::<String>(value).ok());
        Ok(hashes.filter(|hash| self.picture_path(hash).is_some()).collect())
    }
}
