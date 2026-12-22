//! Who may sync: the paired computers, and the codes that let another one in. Kept apart from the
//! library, so the commands for it work while the server runs.
use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use catalogr_core::{hash, today};
use catalogr_sync::Device;
use rusqlite::{Connection, OptionalExtension, params};

pub const CODE_MINUTES: u32 = 10;
/// Wrong codes that may be tried before the open ones are thrown away.
const WRONG_TRIES: u32 = 10;
/// Without the letters and digits that look alike.
const LETTERS: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

pub struct Accounts(Connection);

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs() as i64)
}

fn random(bytes: &mut [u8]) -> Result<()> {
    getrandom::fill(bytes).map_err(|error| anyhow::anyhow!("no random numbers: {error}"))
}

/// The same code however it was typed.
fn plain(code: &str) -> String {
    code.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_uppercase()
}

impl Accounts {
    pub fn open(folder: &Path) -> Result<Self> {
        std::fs::create_dir_all(folder).with_context(|| format!("can't create {}", folder.display()))?;
        let file = folder.join("server.sqlite");
        let db = Connection::open(&file).with_context(|| format!("can't open {}", file.display()))?;
        #[cfg(unix)]
        std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS device (id TEXT PRIMARY KEY, token TEXT UNIQUE NOT NULL, name TEXT NOT NULL, added TEXT NOT NULL, seen TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS code (code TEXT PRIMARY KEY, until INTEGER NOT NULL, wrong INTEGER NOT NULL DEFAULT 0);",
        )?;
        Ok(Self(db))
    }

    /// A new code, written as `ABCD-EFGH`. It works once, for ten minutes.
    pub fn new_code(&self) -> Result<String> {
        let mut letters = String::new();
        while letters.len() < 8 {
            let mut byte = [0];
            random(&mut byte)?;
            // Bytes past the last whole run of the alphabet would make its start likelier.
            if usize::from(byte[0]) < 256 / LETTERS.len() * LETTERS.len() {
                letters.push(char::from(LETTERS[usize::from(byte[0]) % LETTERS.len()]));
            }
        }
        self.0.execute("DELETE FROM code WHERE until < ?1", [now()])?;
        self.0.execute("INSERT INTO code (code, until) VALUES (?1, ?2)", params![hash(letters.as_bytes()), now() + i64::from(CODE_MINUTES) * 60])?;
        Ok(format!("{}-{}", &letters[..4], &letters[4..]))
    }

    /// Uses up a code and returns the new computer's token, or nothing for a wrong one.
    pub fn pair(&self, code: &str, name: &str) -> Result<Option<String>> {
        let used = self.0.execute("DELETE FROM code WHERE code = ?1 AND until >= ?2", params![hash(plain(code).as_bytes()), now()])?;
        if used == 0 {
            self.0.execute("UPDATE code SET wrong = wrong + 1", [])?;
            self.0.execute("DELETE FROM code WHERE wrong >= ?1", [WRONG_TRIES])?;
            return Ok(None);
        }
        let mut bytes = [0; 48];
        random(&mut bytes)?;
        let token: String = bytes[..32].iter().map(|b| format!("{b:02x}")).collect();
        let id: String = bytes[32..].iter().map(|b| format!("{b:02x}")).collect();
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(80).collect();
        let name = if name.is_empty() { "A computer" } else { &name };
        self.0.execute("INSERT INTO device VALUES (?1, ?2, ?3, ?4, ?4)", params![id, hash(token.as_bytes()), name, today()])?;
        Ok(Some(token))
    }

    /// Which computer a token belongs to. Notes that it was seen today.
    pub fn device(&self, token: &str) -> Result<Option<String>> {
        let token = hash(token.as_bytes());
        let id: Option<String> = self.0.query_row("SELECT id FROM device WHERE token = ?1", [&token], |r| r.get(0)).optional()?;
        if id.is_some() {
            self.0.execute("UPDATE device SET seen = ?2 WHERE token = ?1 AND seen <> ?2", params![token, today()])?;
        }
        Ok(id)
    }

    pub fn devices(&self, this: &str) -> Result<Vec<Device>> {
        let mut query = self.0.prepare("SELECT id, name, added, seen FROM device ORDER BY added, name")?;
        let devices = query.query_map([], |r| {
            let id: String = r.get(0)?;
            Ok(Device { this: id == this, id, name: r.get(1)?, added: r.get(2)?, seen: r.get(3)? })
        })?;
        Ok(devices.collect::<Result<_, _>>()?)
    }

    /// Says whether there was such a computer.
    pub fn remove(&self, id: &str) -> Result<bool> {
        Ok(self.0.execute("DELETE FROM device WHERE id = ?1", [id])? > 0)
    }

    /// A copy that is whole even while the server is writing.
    pub fn backup(&self, to: &Path) -> Result<()> {
        self.0.execute("VACUUM INTO ?1", [to.to_string_lossy()])?;
        Ok(())
    }
}
