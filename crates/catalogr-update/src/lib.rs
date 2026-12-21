//! Looks for a newer release on GitHub, downloads the build for this system, checks it and puts it
//! in place of the running copy.
//!
//! Every release has a list of SHA-256 sums signed with a key that only the release workflow has.
//! The public half is below, so a changed download, or a changed release, is refused.
mod install;

use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, anyhow};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};

pub use install::{Method, method};

pub const RELEASES: &str = "https://github.com/Antoinenz/Catalogr/releases/latest";
const LATEST: &str = "https://api.github.com/repos/Antoinenz/Catalogr/releases/latest";

const PUBLIC_KEY: [u8; 32] = [
    0xc3, 0xfa, 0x9c, 0x33, 0x18, 0x5b, 0xee, 0x2b, 0x85, 0x30, 0x08, 0x84, 0xe8, 0xb3, 0xc9, 0x38, 0x80, 0x0a, 0xfe, 0x1f, 0x76, 0x43, 0xb4, 0x13, 0xe4, 0x29,
    0xc0, 0x22, 0xd9, 0x70, 0x96, 0x7d,
];

/// Set for the copy that is started after an update, which has to wait until the old one is gone.
pub const AFTER_UPDATE: &str = "CATALOGR_AFTER_UPDATE";

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    files: Vec<(String, String)>,
}

impl Release {
    fn url(&self, name: &str) -> Result<&str> {
        self.files.iter().find(|(file, _)| file == name).map(|(_, url)| &**url).with_context(|| format!("the release has no {name}"))
    }
}

/// How much of the download is done, in bytes.
#[derive(Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
}

impl Progress {
    pub fn percent(&self) -> u64 {
        self.done.load(Ordering::Relaxed) * 100 / self.total.load(Ordering::Relaxed).max(1)
    }
}

/// The latest release, if it is newer than this build.
pub fn check() -> Result<Option<Release>> {
    let answer = match get(LATEST) {
        // Only pre-releases so far, or none at all.
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        answer => answer.context("GitHub can't be reached")?,
    };
    let release: serde_json::Value = serde_json::from_reader(answer.into_body().into_reader()).context("GitHub's answer can't be read")?;
    let version = release["tag_name"].as_str().unwrap_or_default().trim_start_matches('v');
    if !is_newer(version, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let files = release["assets"].as_array().into_iter().flatten();
    let files = files.filter_map(|file| Some((file["name"].as_str()?.into(), file["browser_download_url"].as_str()?.into())));
    Ok(Some(Release { version: version.into(), files: files.collect() }))
}

/// Downloads, checks and installs a release. The caller has to quit afterwards, and with `restart`
/// the new version opens once it has.
pub fn install(release: &Release, method: &Method, progress: &Progress, restart: bool) -> Result<()> {
    let name = method.file().context("this copy can't update itself")?;
    let small = |name| -> Result<Vec<u8>> {
        let mut bytes = vec![];
        get(release.url(name)?)?.into_body().into_reader().take(1 << 20).read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let sum = signed_sum(&small("SHA256SUMS")?, &small("SHA256SUMS.sig")?, name)?;
    let folder = tempfile::Builder::new().prefix(".catalogr-update-").tempdir_in(method.scratch()?).context("there is no room for the download")?;
    let file = folder.path().join(name);
    if download(release.url(name)?, &file, progress)? != sum {
        return Err(anyhow!("the download is damaged, so it wasn't installed"));
    }
    method.apply(&file, folder.path(), restart)
}

fn is_newer(candidate: &str, current: &str) -> bool {
    let parse = |version: &str| version.split('.').map(|part| part.parse::<u64>().ok()).collect::<Option<Vec<_>>>().filter(|parts| parts.len() == 3);
    parse(candidate).is_some_and(|candidate| parse(current).is_some_and(|current| candidate > current))
}

fn get(url: &str) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    // ring builds everywhere without a C toolchain. Installing it again does nothing.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    ureq::get(url).header("User-Agent", concat!("catalogr/", env!("CARGO_PKG_VERSION"))).call()
}

/// Checks the signature of a list of sums, and returns the one for a file.
fn signed_sum(sums: &[u8], signature: &[u8], name: &str) -> Result<String> {
    let signature = Signature::from_slice(signature).context("the update isn't signed properly, so it wasn't installed")?;
    VerifyingKey::from_bytes(&PUBLIC_KEY)?.verify(sums, &signature).context("the update isn't signed by Catalogr, so it wasn't installed")?;
    let sums = String::from_utf8_lossy(sums);
    let lines = sums.lines().filter_map(|line| line.split_once(char::is_whitespace));
    let mut named = lines.filter(|(_, file)| file.trim().trim_start_matches('*') == name);
    named.next().map(|(sum, _)| sum.to_lowercase()).with_context(|| format!("the release has no sum for {name}"))
}

fn download(url: &str, to: &std::path::Path, progress: &Progress) -> Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Write;
    let answer = get(url).context("the download didn't start")?;
    let length = answer.headers().get("content-length").and_then(|length| length.to_str().ok()?.parse().ok());
    progress.total.store(length.unwrap_or(0), Ordering::Relaxed);
    let (mut from, mut file, mut sum) = (answer.into_body().into_reader(), std::fs::File::create(to)?, Sha256::new());
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = from.read(&mut buffer).context("the download stopped")?;
        if read == 0 {
            break;
        }
        sum.update(&buffer[..read]);
        file.write_all(&buffer[..read])?;
        progress.done.fetch_add(read as u64, Ordering::Relaxed);
    }
    file.sync_all()?;
    Ok(sum.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_newer_versions_count() {
        assert!(is_newer("0.1.0", "0.0.9") && is_newer("1.0.0", "0.9.9") && is_newer("0.10.0", "0.9.0"));
        assert!(!is_newer("0.1.0", "0.1.0") && !is_newer("0.0.9", "0.1.0") && !is_newer("", "0.1.0") && !is_newer("0.2.0-beta", "0.1.0"));
    }

    /// The files are from the release of version 0.0.1.
    #[test]
    fn a_changed_release_is_refused() {
        let (sums, signature) = (include_bytes!("../tests/SHA256SUMS"), include_bytes!("../tests/SHA256SUMS.sig"));
        assert_eq!(signed_sum(sums, signature, "Catalogr-macos-universal.zip").unwrap().len(), 64);
        assert!(signed_sum(sums, signature, "other.zip").is_err());
        assert!(signed_sum(sums, &signature[1..], "Catalogr-macos-universal.zip").is_err());
        let mut changed = sums.to_vec();
        changed[0] ^= 1;
        assert!(signed_sum(&changed, signature, "Catalogr-macos-universal.zip").is_err());
    }

    /// Every way to install has to be a file that the release workflow makes.
    #[test]
    fn the_file_for_this_system_is_in_a_release() {
        let sums = String::from_utf8_lossy(include_bytes!("../tests/SHA256SUMS"));
        for method in [Method::Bundle("Catalogr.app".into()), Method::Installer, Method::Replace] {
            assert!(sums.contains(method.file().unwrap()), "{method:?}");
        }
    }

    /// Asks GitHub, so it only runs with `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn github_answers() {
        check().unwrap();
    }
}
