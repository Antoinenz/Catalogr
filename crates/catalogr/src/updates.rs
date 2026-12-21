//! Offers a newer version in the sidebar, and installs it when asked.
use std::{sync::Arc, time::Duration};

use anyhow::{Result, bail};
use catalogr_update::{Method, Progress, RELEASES, Release};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, div, px};

use crate::app::Catalogr;
use crate::parts::{link, said};
use crate::theme::Theme;

const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

pub enum Update {
    Ready(Release),
    Installing(Release, Arc<Progress>),
}

impl Catalogr {
    pub fn watch_for_updates(&mut self, cx: &mut Context<Self>) {
        if cfg!(debug_assertions) {
            return;
        }
        cx.spawn(async move |this, cx| {
            while this.update(cx, |this, cx| this.look_for_update(false, cx)).is_ok() {
                cx.background_executor().timer(EVERY).await;
            }
        })
        .detach();
    }

    /// Only says that there is nothing new, or that it can't tell, when somebody asked.
    pub fn look_for_update(&mut self, asked: bool, cx: &mut Context<Self>) {
        if matches!(self.update, Some(Update::Installing(..))) {
            return;
        }
        let found = cx.background_spawn(async { catalogr_update::check() });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            _ = this.update(cx, |this, cx| match found {
                Ok(Some(release)) => {
                    if asked {
                        this.tell(format!("Version {} is out.", release.version), false, cx);
                    }
                    this.update = Some(Update::Ready(release));
                    cx.notify();
                }
                Ok(None) if asked => this.tell("This is the latest version.", false, cx),
                Err(error) if asked => this.tell(format!("Can't look for updates: {error:#}."), false, cx),
                _ => {}
            });
        })
        .detach();
    }

    fn install_update(&mut self, release: Release, cx: &mut Context<Self>) {
        let method = catalogr_update::method();
        if let Method::ByHand(reason) = method {
            cx.open_url(RELEASES);
            return self.tell(format!("{reason} The new version is on the page that just opened."), false, cx);
        }
        let progress = Arc::new(Progress::default());
        self.update = Some(Update::Installing(release.clone(), progress.clone()));
        let installed = cx.background_spawn({
            let release = release.clone();
            async move { catalogr_update::install(&release, &method, &progress, true) }
        });
        cx.spawn(async move |this, cx| {
            let installed = installed.await;
            _ = this.update(cx, |this, cx| match installed {
                Ok(()) => cx.quit(),
                Err(error) => {
                    this.update = Some(Update::Ready(release));
                    this.tell(format!("Not updated: {error:#}."), false, cx);
                }
            });
        })
        .detach();
        // Keeps the percentage moving.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(200)).await;
                let going = this.update(cx, |this, cx| {
                    cx.notify();
                    matches!(this.update, Some(Update::Installing(..)))
                });
                if !going.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn render_update(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(match self.update.as_ref()? {
            Update::Ready(release) => {
                let ready = release.clone();
                link("update", format!("Update to {}", release.version), t)
                    .px(px(8.))
                    .py(px(3.))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.stop_editing(true, window, cx);
                        this.install_update(ready.clone(), cx);
                    }))
                    .into_any_element()
            }
            Update::Installing(release, progress) => {
                let text = format!("Updating to {}, {}%", release.version, progress.percent());
                div().px(px(8.)).py(px(3.)).text_color(t.dim).child(said("updating", text)).into_any_element()
            }
        })
    }
}

/// `catalogr --update`
pub fn update_now() -> Result<()> {
    let Some(release) = catalogr_update::check()? else {
        println!("Catalogr {} is the latest version.", env!("CARGO_PKG_VERSION"));
        return Ok(());
    };
    let method = catalogr_update::method();
    if let Method::ByHand(reason) = method {
        bail!("version {} is out. {reason} Get it from {RELEASES}", release.version);
    }
    println!("Updating to {}.", release.version);
    catalogr_update::install(&release, &method, &Progress::default(), false)?;
    println!("Done.");
    Ok(())
}
