//! Putting a downloaded release in place, which each system does its own way.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};

use crate::AFTER_UPDATE;

/// How this copy can be updated.
#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)] // Each system uses only some of them.
pub enum Method {
    /// Replace the app bundle at this path.
    Bundle(PathBuf),
    /// Run the new Windows installer without its questions.
    Installer,
    /// Replace the program itself: the Windows zip and the Linux tarball.
    Replace,
    /// Not from here. The reason is for the person to read.
    ByHand(&'static str),
}

/// How the running copy can be updated.
pub fn method() -> Method {
    if cfg!(debug_assertions) {
        return Method::ByHand("This is a development build.");
    }
    match std::env::current_exe().and_then(|exe| exe.canonicalize()) {
        Ok(exe) => method_for(&exe),
        Err(_) => Method::ByHand("Catalogr can't tell where it is installed."),
    }
}

#[cfg(target_os = "macos")]
fn method_for(exe: &Path) -> Method {
    match exe.ancestors().nth(3).filter(|bundle| bundle.extension().is_some_and(|e| e == "app")) {
        None => Method::ByHand("Only the app can update itself."),
        // macOS runs a freshly downloaded app from a hidden copy until it is moved.
        Some(bundle) if bundle.to_string_lossy().contains("/AppTranslocation/") => Method::ByHand("Move Catalogr to Applications first."),
        Some(bundle) => Method::Bundle(bundle.into()),
    }
}

#[cfg(windows)]
fn method_for(exe: &Path) -> Method {
    match exe.parent() {
        Some(folder) if folder.join("unins000.exe").exists() => Method::Installer,
        Some(folder) if can_write(folder) => Method::Replace,
        _ => Method::ByHand("Catalogr can't write to its own folder."),
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn method_for(exe: &Path) -> Method {
    match exe.parent() {
        _ if exe.starts_with("/usr") => Method::ByHand("This copy was installed from a package."),
        Some(folder) if can_write(folder) => Method::Replace,
        _ => Method::ByHand("Catalogr can't write to its own folder."),
    }
}

fn can_write(folder: &Path) -> bool {
    tempfile::tempfile_in(folder).is_ok()
}

impl Method {
    /// The file from a release that this needs.
    pub fn file(&self) -> Option<&'static str> {
        Some(match self {
            Method::Bundle(_) => "Catalogr-macos-universal.zip",
            Method::Installer => "catalogr-setup-windows-x86_64.exe",
            Method::Replace if cfg!(windows) => "catalogr-windows-x86_64.zip",
            Method::Replace if cfg!(target_arch = "aarch64") => "catalogr-linux-aarch64.tar.gz",
            Method::Replace => "catalogr-linux-x86_64.tar.gz",
            Method::ByHand(_) => return None,
        })
    }

    /// Where to unpack. On the drive the app is on, the last step is only a rename.
    pub(crate) fn scratch(&self) -> Result<PathBuf> {
        let folder = match self {
            Method::Bundle(bundle) => bundle.parent().map(Path::to_path_buf),
            Method::Replace => std::env::current_exe()?.parent().map(Path::to_path_buf),
            _ => None,
        };
        Ok(folder.filter(|folder| can_write(folder)).unwrap_or_else(std::env::temp_dir))
    }

    pub(crate) fn apply(&self, file: &Path, scratch: &Path, restart: bool) -> Result<()> {
        match self {
            Method::Bundle(bundle) => {
                replace_bundle(bundle, file, scratch)?;
                if restart { start_after_exit(bundle) } else { Ok(()) }
            }
            Method::Installer => {
                // Out of the scratch folder, which is deleted before the installer is done.
                let setup = std::env::temp_dir().join("catalogr-setup.exe");
                fs::copy(file, &setup)?;
                let quiet = ["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"];
                Command::new(&setup).args(quiet).spawn().context("the installer didn't start")?;
                Ok(()) // It opens the new version itself.
            }
            Method::Replace => {
                let program = scratch.join("catalogr-new");
                unpack_program(file, &program)?;
                self_replace::self_replace(&program).context("the old version can't be replaced")?;
                if restart { start_after_exit(&std::env::current_exe()?) } else { Ok(()) }
            }
            Method::ByHand(reason) => bail!("{reason}"),
        }
    }
}

fn replace_bundle(bundle: &Path, zip: &Path, scratch: &Path) -> Result<()> {
    let unpacked = scratch.join("unpacked");
    let done = Command::new("ditto").args(["-x", "-k"]).arg(zip).arg(&unpacked).status()?;
    let new = unpacked.join("Catalogr.app");
    ensure!(done.success() && new.join("Contents/MacOS/catalogr").exists(), "the download can't be unpacked");
    if needs_admin(bundle) {
        return replace_as_admin(bundle, &new);
    }
    let old = scratch.join("old.app");
    fs::rename(bundle, &old).context("the old version can't be moved aside")?;
    if let Err(error) = fs::rename(&new, bundle) {
        fs::rename(&old, bundle).context("the old version can't be put back")?;
        return Err(error).context("the new version can't be put in place");
    }
    Ok(())
}

/// Moving an app aside takes writing to its folder and to the app itself. The second fails for an
/// app that another account on the same Mac installed.
fn needs_admin(bundle: &Path) -> bool {
    !(bundle.parent().is_some_and(can_write) && can_write(bundle))
}

/// Lets macOS ask for Touch ID or an administrator's password.
fn replace_as_admin(bundle: &Path, new: &Path) -> Result<()> {
    let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"));
    let (bundle, new) = (quote(bundle), quote(new));
    let old = format!("{bundle}.old");
    let shell = format!("rm -rf {old} && mv {bundle} {old} && {{ mv {new} {bundle} || {{ mv {old} {bundle}; exit 1; }}; }} && rm -rf {old}");
    let shell = shell.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("do shell script \"{shell}\" with prompt \"Catalogr wants to install an update.\" with administrator privileges");
    let done = Command::new("osascript").arg("-e").arg(script).output()?;
    let problem = String::from_utf8_lossy(&done.stderr);
    ensure!(!problem.contains("-128"), "the update was cancelled");
    ensure!(done.status.success(), "the new version can't be put in place: {}", problem.trim());
    Ok(())
}

fn unpack_program(archive: &Path, to: &Path) -> Result<()> {
    let name = if cfg!(windows) { "catalogr.exe" } else { "catalogr" };
    let mut to_file = fs::File::create(to)?;
    let from = fs::File::open(archive)?;
    let mut found = false;
    if archive.extension().is_some_and(|e| e == "zip") {
        let mut zip = zip::ZipArchive::new(from)?;
        for ix in 0..zip.len() {
            let mut entry = zip.by_index(ix)?;
            if !found && entry.enclosed_name().is_some_and(|path| path.file_name().is_some_and(|file| file == name)) {
                io::copy(&mut entry, &mut to_file)?;
                found = true;
            }
        }
    } else {
        for entry in tar::Archive::new(flate2::read::GzDecoder::new(from)).entries()? {
            let mut entry = entry?;
            if !found && entry.header().entry_type().is_file() && entry.path()?.file_name().is_some_and(|file| file == name) {
                io::copy(&mut entry, &mut to_file)?;
                found = true;
            }
        }
    }
    ensure!(found, "the download has no {name} in it");
    #[cfg(unix)]
    fs::set_permissions(to, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    Ok(())
}

/// Opens an app bundle or a program once this one has quit.
fn start_after_exit(target: &Path) -> Result<()> {
    if cfg!(windows) {
        Command::new(target).env(AFTER_UPDATE, "1").spawn()?;
        return Ok(());
    }
    // macOS can take a moment to notice that the old copy is gone. Opened too early, it only brings
    // that one forward and nothing starts, so this looks whether the new one runs and tries again.
    let open = if target.extension().is_some_and(|e| e == "app") {
        "sleep 1; for i in 1 2 3; do open -n \"$1\"; sleep 4; pgrep -f \"$1/Contents/MacOS/\" >/dev/null && exit 0; done"
    } else {
        "\"$1\" >/dev/null 2>&1 &"
    };
    let script = format!("while kill -0 {} 2>/dev/null; do sleep 0.2; done; {open}", std::process::id());
    Command::new("/bin/sh").args(["-c", &script, "sh"]).arg(target).env(AFTER_UPDATE, "1").spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: [(&str, &str); 2] = [("catalogr/README.md", "read"), ("catalogr/PROGRAM", "program")];

    fn tarball(path: &Path, program: &str) {
        let gz = flate2::write::GzEncoder::new(fs::File::create(path).unwrap(), Default::default());
        let mut tar = tar::Builder::new(gz);
        for (name, text) in FILES {
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            tar.append_data(&mut header, name.replace("PROGRAM", program), text.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
    }

    fn zip(path: &Path, program: &str) {
        let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, text) in FILES {
            zip.start_file(name.replace("PROGRAM", program), zip::write::SimpleFileOptions::default()).unwrap();
            io::Write::write_all(&mut zip, text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn the_program_is_found_in_either_archive() {
        let folder = tempfile::tempdir().unwrap();
        let (tar_path, zip_path, program) = (folder.path().join("a.tar.gz"), folder.path().join("a.zip"), folder.path().join("program"));
        let name = if cfg!(windows) { "catalogr.exe" } else { "catalogr" };
        tarball(&tar_path, name);
        zip(&zip_path, name);
        for archive in [&tar_path, &zip_path] {
            unpack_program(archive, &program).unwrap();
            assert_eq!(fs::read(&program).unwrap(), b"program");
        }
        zip(&zip_path, "something-else");
        assert!(unpack_program(&zip_path, &program).is_err());
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn an_app_replaces_the_old_one() {
        let folder = tempfile::tempdir().unwrap();
        let app = |name: &str, text: &str| {
            let app = folder.path().join(name);
            fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
            fs::write(app.join("Contents/MacOS/catalogr"), text).unwrap();
            app
        };
        let (new, bundle) = (app("new/Catalogr.app", "new"), app("Renamed.app", "old"));
        let zip = folder.path().join("new.zip");
        assert!(Command::new("ditto").args(["-c", "-k", "--keepParent"]).arg(&new).arg(&zip).status().unwrap().success());
        let scratch = tempfile::tempdir_in(folder.path()).unwrap();
        assert_eq!(method_for(&bundle.join("Contents/MacOS/catalogr")), Method::Bundle(bundle.clone()));
        assert!(!needs_admin(&bundle));
        replace_bundle(&bundle, &zip, scratch.path()).unwrap();
        assert_eq!(fs::read_to_string(bundle.join("Contents/MacOS/catalogr")).unwrap(), "new");
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn an_app_this_person_cannot_change_needs_an_administrator() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let bundle = folder.path().join("Catalogr.app");
        fs::create_dir(&bundle).unwrap();
        let may = |mode| fs::set_permissions(&bundle, fs::Permissions::from_mode(mode)).unwrap();
        may(0o555);
        assert!(needs_admin(&bundle));
        may(0o755);
    }
}
