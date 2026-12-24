//! The computer's side. A round is split in three so that the library is only touched between the
//! slow parts: [`prepare`] reads what to send, [`Server::sync`] sends it, [`apply`] takes in the answer.
use std::{io::Read, path::Path, process::Command, time::Duration};

use anyhow::{Context, Result, bail, ensure};
use catalogr_core::{Library, Pack};
use serde::{Serialize, de::DeserializeOwned};

use crate::{Code, Device, Hashes, PairRequest, PairResponse, SEND_AT_ONCE, SyncRequest, SyncResponse};

/// The settings a library keeps about its server.
const URL: &str = "sync.server";
const TOKEN: &str = "sync.token";
/// How far into its own log this computer has sent.
const SENT: &str = "sync.sent";
/// How far into the server's log it has seen, and what was there.
const SEEN: &str = "sync.seen";
const MARK: &str = "sync.mark";

/// Pictures and file lists larger than this aren't sent.
const LARGEST_FILE: u64 = 32 << 20;

/// A server and this computer's way in.
#[derive(Clone, Debug, PartialEq)]
pub struct Server {
    pub url: String,
    token: String,
}

/// Turns what somebody types into an address. Without `http://` or `https://` it is taken to be secure.
pub fn address(typed: &str) -> Result<String> {
    let typed = typed.trim().trim_end_matches('/');
    ensure!(!typed.is_empty() && !typed.contains(char::is_whitespace), "'{typed}' isn't an address");
    if typed.starts_with("http://") || typed.starts_with("https://") {
        Ok(typed.into())
    } else {
        ensure!(!typed.contains("://"), "'{typed}' isn't a web address");
        Ok(format!("https://{typed}"))
    }
}

/// What the computer calls itself, for the list of paired ones.
pub fn computer_name() -> String {
    let said = |program: &str, args: &[&str]| {
        let out = Command::new(program).args(args).output().ok().filter(|out| out.status.success())?;
        Some(String::from_utf8_lossy(&out.stdout).trim().trim_end_matches(".local").to_string()).filter(|name| !name.is_empty())
    };
    let mac = cfg!(target_os = "macos").then(|| said("scutil", &["--get", "ComputerName"])).flatten();
    mac.or_else(|| said("hostname", &[])).unwrap_or_else(|| "A computer".into())
}

fn agent() -> ureq::Agent {
    // ring builds everywhere without a C toolchain. Installing it again does nothing.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(60))).timeout_connect(Some(Duration::from_secs(10)));
    // A refusal comes with its reason in the body.
    config.http_status_as_error(false).build().into()
}

/// Turns an answer that isn't a success into what the server said about it.
fn checked(answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<ureq::Body> {
    let answer = answer.map_err(|error| anyhow::anyhow!("the server can't be reached ({error})"))?;
    let status = answer.status();
    let body = answer.into_body();
    if status.is_success() {
        return Ok(body);
    }
    let mut said = String::new();
    body.into_reader().take(300).read_to_string(&mut said).ok();
    match status.as_u16() {
        401 => bail!("the server doesn't know this computer any more. Pair it again"),
        _ if !said.trim().is_empty() && !said.contains('<') => bail!("{}", said.trim()),
        _ => bail!("the server answered {status}. Is the address right?"),
    }
}

fn read<T: DeserializeOwned>(body: ureq::Body) -> Result<T> {
    serde_json::from_reader(body.into_reader()).context("the answer isn't from a Catalogr server")
}

fn post(url: String, token: Option<&str>, value: &impl Serialize) -> Result<ureq::Body> {
    let mut request = agent().post(url).header("Content-Type", "application/json");
    if let Some(token) = token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    checked(request.send(serde_json::to_vec(value)?))
}

impl Server {
    /// Pairs with a server, using a code it or another paired computer gave.
    pub fn pair(typed: &str, code: &str, name: &str) -> Result<Server> {
        let url = address(typed)?;
        let request = PairRequest { code: code.trim().into(), name: name.into() };
        let answer: PairResponse = read(post(format!("{url}/pair"), None, &request)?)?;
        Ok(Server { url, token: answer.token })
    }

    /// The server a library is paired with, if it is.
    pub fn of(library: &Library) -> Result<Option<Server>> {
        let (url, token) = (library.setting(URL)?, library.setting(TOKEN)?);
        Ok(url.zip(token).map(|(url, token)| Server { url, token }))
    }

    /// Remembers this server, and starts from the beginning of both logs.
    pub fn keep(&self, library: &Library) -> Result<()> {
        forget(library)?;
        library.set_setting(URL, Some(&self.url))?;
        library.set_setting(TOKEN, Some(&self.token))
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        read(checked(agent().get(format!("{}{path}", self.url)).header("Authorization", format!("Bearer {}", self.token)).call())?)
    }

    pub fn sync(&self, request: &SyncRequest) -> Result<SyncResponse> {
        read(post(format!("{}/sync", self.url), Some(&self.token), request)?)
    }

    pub fn devices(&self) -> Result<Vec<Device>> {
        self.get("/devices")
    }

    /// Takes a computer off the list, so its token stops working. `this` is the one asking.
    pub fn remove(&self, id: &str) -> Result<()> {
        let url = format!("{}/devices/{id}", self.url);
        checked(agent().delete(url).header("Authorization", format!("Bearer {}", self.token)).call()).map(|_| ())
    }

    pub fn code(&self) -> Result<Code> {
        read(post(format!("{}/codes", self.url), Some(&self.token), &())?)
    }

    /// Makes sure both sides have the pictures the library points to. `folder` is the library's
    /// folder of pictures. Says how many came.
    pub fn exchange_files(&self, folder: &Path, hashes: &[String]) -> Result<usize> {
        if hashes.is_empty() {
            return Ok(0);
        }
        std::fs::create_dir_all(folder).with_context(|| format!("can't create {}", folder.display()))?;
        // The server takes nothing larger, and one such file shouldn't stop the rest.
        let fits = |path: &Path| std::fs::metadata(path).is_ok_and(|file| file.len() <= LARGEST_FILE);
        let asked = Hashes { hashes: hashes.to_vec() };
        let lacking: Hashes = read(post(format!("{}/missing", self.url), Some(&self.token), &asked)?)?;
        for hash in &lacking.hashes {
            // Only send what was asked about.
            let Some(path) = hashes.contains(hash).then(|| folder.join(hash)).filter(|path| fits(path)) else { continue };
            let bytes = std::fs::read(&path).with_context(|| format!("can't read {}", path.display()))?;
            let url = format!("{}/blob/{hash}", self.url);
            checked(agent().put(url).header("Authorization", format!("Bearer {}", self.token)).send(&bytes[..]))?;
        }
        let mut came = 0;
        for hash in hashes.iter().filter(|hash| !folder.join(hash).exists() && !lacking.hashes.contains(hash)) {
            let url = format!("{}/blob/{hash}", self.url);
            let body = checked(agent().get(url).header("Authorization", format!("Bearer {}", self.token)).call())?;
            let mut bytes = vec![];
            body.into_reader().take(LARGEST_FILE).read_to_end(&mut bytes).context("a file stopped half way")?;
            ensure!(catalogr_core::hash(&bytes) == *hash, "a file from the server is damaged");
            let unfinished = folder.join(format!("{hash}.part"));
            std::fs::write(&unfinished, &bytes).and_then(|()| std::fs::rename(&unfinished, folder.join(hash))).context("can't save a file")?;
            came += 1;
        }
        Ok(came)
    }
}

/// Fetches the list of models a web server offers pictures of, if the library should have it. The
/// server is a plain folder of files: `models.json` and the pictures it names, which is what a
/// library's `models` folder holds. `library` is the library's folder. Says whether a list came.
/// The pictures are left for [`download_pictures`].
pub fn download_pack(url: &str, library: &Path) -> Result<bool> {
    let url = address(url)?;
    let mut there: Pack = read(checked(agent().get(format!("{url}/models.json")).call())?)?;
    // Far more than the makers sell.
    ensure!(there.models.len() <= 20_000, "that isn't a picture pack");
    there.downloaded = true;
    if !there.replaces(&Pack::open(library)) {
        return Ok(false);
    }
    there.save(library)?;
    Ok(true)
}

/// Fetches those of a web server's pictures that the library doesn't have yet.
pub fn download_pictures(url: &str, library: &Path, hashes: &[String]) -> Result<()> {
    let url = address(url)?;
    // One connection for them all.
    let agent = agent();
    std::fs::create_dir_all(library.join("models")).context("can't make the folder for the pictures")?;
    for hash in hashes {
        let path = Pack::picture_path(library, hash).context("the list of models is damaged")?;
        if path.exists() {
            continue;
        }
        let body = checked(agent.get(format!("{url}/{hash}")).call())?;
        let mut bytes = vec![];
        body.into_reader().take(LARGEST_FILE).read_to_end(&mut bytes).context("a picture stopped half way")?;
        ensure!(catalogr_core::hash(&bytes) == *hash, "a picture is damaged");
        let unfinished = path.with_extension("part");
        std::fs::write(&unfinished, &bytes).and_then(|()| std::fs::rename(&unfinished, &path)).context("can't save a picture")?;
    }
    Ok(())
}

/// Stops syncing, without a word to the server.
pub fn forget(library: &Library) -> Result<()> {
    for name in [URL, TOKEN, SENT, SEEN, MARK] {
        library.set_setting(name, None)?;
    }
    Ok(())
}

fn number(library: &Library, name: &str) -> Result<i64> {
    Ok(library.setting(name)?.and_then(|value| value.parse().ok()).unwrap_or(0))
}

/// What one round sends.
pub struct Round {
    pub request: SyncRequest,
    /// How far into this computer's log the changes being sent go.
    sent_to: i64,
}

pub fn prepare(library: &Library) -> Result<Round> {
    let (changes, sent_to) = library.changes_after(number(library, SENT)?, SEND_AT_ONCE)?;
    let request = SyncRequest { since: number(library, SEEN)?, mark: library.setting(MARK)?, changes };
    Ok(Round { request, sent_to })
}

/// What a round did.
#[derive(Default, Debug, PartialEq)]
pub struct Applied {
    /// Changes came in, so what is on the screen may be out of date.
    pub changed: bool,
    /// Another round is needed to finish.
    pub more: bool,
}

pub fn apply(library: &mut Library, round: Round, answer: SyncResponse) -> Result<Applied> {
    if answer.restart {
        for name in [SENT, SEEN, MARK] {
            library.set_setting(name, None)?;
        }
        return Ok(Applied { changed: false, more: true });
    }
    let before = library.last_change()?;
    library.merge(&answer.changes)?;
    // What just came in is at the end of this log and doesn't need sending back. Unless something
    // was edited while the round was under way, which still does.
    let sent = if before == round.sent_to { library.last_change()? } else { round.sent_to };
    library.set_setting(SENT, Some(&sent.to_string()))?;
    library.set_setting(SEEN, Some(&answer.position.to_string()))?;
    library.set_setting(MARK, answer.mark.as_deref())?;
    Ok(Applied { changed: !answer.changes.is_empty(), more: answer.more || before > round.sent_to })
}

/// A whole sync in one go, for the command line and tests. Says whether anything came in.
pub fn sync_all(library: &mut Library) -> Result<bool> {
    let server = Server::of(library)?.context("this library isn't paired with a server")?;
    let mut changed = false;
    // Far more than a library of drives needs, and no chance of going round for ever.
    for _ in 0..1000 {
        let round = prepare(library)?;
        let answer = server.sync(&round.request)?;
        let applied = apply(library, round, answer)?;
        changed |= applied.changed;
        if !applied.more {
            break;
        }
    }
    let came = server.exchange_files(&library.folder().join("pictures"), &library.picture_hashes()?)?
        + server.exchange_files(&library.lists_folder(), &library.list_hashes()?)?;
    Ok(changed || came > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_secure_unless_it_says_otherwise() {
        assert_eq!(address(" example.ts.net:8446/ ").unwrap(), "https://example.ts.net:8446");
        assert_eq!(address("http://192.168.1.5:8446").unwrap(), "http://192.168.1.5:8446");
        for wrong in ["", "two words", "ftp://example.com"] {
            assert!(address(wrong).is_err(), "{wrong}");
        }
    }
}
