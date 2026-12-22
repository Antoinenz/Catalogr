//! Listing the files on a drive that is plugged in, in the background and one drive at a time.
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::Result;
use catalogr_core::{Listed, Walked, count, difference_text, now_stamp};
use gpui_kit::{AppContext as _, Context};

use crate::app::Catalogr;

/// The setting that says whether drives are listed when they are plugged in, on this computer.
const AUTO: &str = "lists.auto";
/// How often the number of files found is shown anew.
const SHOWN_EVERY: Duration = Duration::from_millis(300);

#[derive(Default)]
pub struct Listing {
    /// Drives waiting their turn.
    waiting: VecDeque<String>,
    pub running: Option<Running>,
}

pub struct Running {
    pub drive: String,
    /// Files and folders found so far.
    pub found: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

/// A mounted volume: its IDs, its name and where it is.
type Volume = (Vec<String>, String, PathBuf);

impl Catalogr {
    pub fn lists_by_itself(&self) -> bool {
        self.library.setting(AUTO).ok().flatten().as_deref() != Some("off")
    }

    pub fn toggle_listing(&mut self, cx: &mut Context<Self>) {
        let on = !self.lists_by_itself();
        if let Err(error) = self.library.set_setting(AUTO, (!on).then_some("off")) {
            return self.tell(format!("Not saved: {error:#}."), false, cx);
        }
        let said = if on { "Files are listed when a drive is plugged in." } else { "Files are no longer listed by themselves." };
        self.tell(said, false, cx);
    }

    /// Lists a drive that has just been plugged in, unless that is turned off.
    pub fn list_if_wanted(&mut self, drive: &str, cx: &mut Context<Self>) {
        if self.lists_by_itself() && self.drive(drive).is_some_and(|d| !d.no_list) {
            self.list_files(drive, cx);
        }
    }

    /// Whether a drive is being listed or waits for it.
    pub fn is_listing(&self, drive: &str) -> bool {
        self.listing.running.as_ref().is_some_and(|r| r.drive == drive) || self.listing.waiting.iter().any(|d| d == drive)
    }

    pub fn list_files(&mut self, drive: &str, cx: &mut Context<Self>) {
        if !self.is_listing(drive) {
            self.listing.waiting.push_back(drive.into());
            self.list_next(cx);
        }
    }

    pub fn stop_listing(&mut self, cx: &mut Context<Self>) {
        self.listing.waiting.clear();
        if let Some(running) = &self.listing.running {
            running.stop.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    /// Called when drives have been pulled out.
    pub fn stop_listing_gone(&mut self) {
        if let Some(running) = &self.listing.running
            && self.plugged_as(&running.drive).is_none()
        {
            running.stop.store(true, Ordering::Relaxed);
        }
    }

    fn mounted(&self, drive: &str) -> Vec<Volume> {
        let volumes = self.plugged_as(drive).into_iter().flat_map(|p| p.volumes.iter());
        volumes.filter_map(|v| v.mounted.clone().filter(|path| path.is_dir()).map(|path| (v.ids.clone(), v.name.clone(), path))).collect()
    }

    fn list_next(&mut self, cx: &mut Context<Self>) {
        if self.listing.running.is_some() {
            return;
        }
        let (drive, volumes) = loop {
            let Some(drive) = self.listing.waiting.pop_front() else { return };
            let volumes = self.mounted(&drive);
            if !volumes.is_empty() {
                break (drive, volumes);
            }
        };
        let (found, stop) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
        self.listing.running = Some(Running { drive: drive.clone(), found: found.clone(), stop: stop.clone() });
        cx.notify();
        let running = stop.clone();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(SHOWN_EVERY).await;
                let going = this.update(cx, |this, cx| {
                    cx.notify();
                    this.listing.running.as_ref().is_some_and(|r| Arc::ptr_eq(&r.stop, &running))
                });
                if !going.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            for (ids, name, path) in volumes {
                let (stop, found) = (stop.clone(), found.clone());
                let walked = cx.background_spawn(async move { catalogr_drives::walk(&path, &stop, &found) }).await;
                let go_on = this.update(cx, |this, cx| this.listed(&drive, &ids, &name, walked, cx));
                if !go_on.unwrap_or(false) {
                    break;
                }
            }
            _ = this.update(cx, |this, cx| {
                this.listing.running = None;
                this.list_next(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Takes in what was found on a volume. Says whether to go on with the drive's other volumes.
    fn listed(&mut self, drive: &str, ids: &[String], name: &str, walked: Result<Walked>, cx: &mut Context<Self>) -> bool {
        let stopped = self.listing.running.as_ref().is_some_and(|r| r.stop.load(Ordering::Relaxed));
        let Some(title) = self.drive(drive).map(|d| d.title()) else { return false };
        let walked = match walked {
            Ok(walked) if !stopped => walked,
            Err(error) if !stopped => {
                self.tell(format!("Can't list the files on {title}: {error:#}."), false, cx);
                return false;
            }
            _ => return false,
        };
        match self.library.add_list(drive, ids, name, walked, &now_stamp()) {
            Ok(listed) => {
                self.sync_soon(cx);
                self.reload(Ok(()), cx);
                if let Some(said) = summary(&title, &listed) {
                    self.tell(said, false, cx);
                }
                true
            }
            Err(error) => {
                self.tell(format!("Can't keep the list of files on {title}: {error:#}."), false, cx);
                false
            }
        }
    }
}

/// What is worth saying about a new list. Nothing, if the drive holds what it did.
fn summary(title: &str, listed: &Listed) -> Option<String> {
    match listed.difference {
        _ if listed.emptied => Some(format!("{title} has been emptied.")),
        None => Some(format!("Listed {} on {title}.", count(listed.files, "file"))),
        Some(difference) => {
            let said = difference_text(difference);
            (!said.is_empty()).then(|| format!("{title}: {said}."))
        }
    }
}
