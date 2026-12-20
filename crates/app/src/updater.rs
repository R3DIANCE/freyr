//! Update state for the UI: periodic checks, background download and install,
//! and the release list shown in the changelog.

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
    time::Duration,
};

use gpui::{Context, Task};

use crate::update::{self, Release, Version};

const FIRST_CHECK: Duration = Duration::from_secs(8);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const DONE: u32 = u32::MAX;

#[derive(Clone, Debug)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading { version: Version, progress: f32 },
    /// Installed on disk; takes effect at the next (silent) relaunch.
    Ready(Version),
    Failed(String),
}

pub struct Updater {
    pub state: UpdateState,
    /// Releases newest first, for the changelog.
    pub releases: Vec<Release>,
    pub releases_error: Option<String>,
    pub loading: bool,
    /// Install automatically when an update is found.
    pub auto_install: bool,
    staging: PathBuf,
    _timer: Option<Task<()>>,
}

impl Updater {
    pub fn new(staging: PathBuf, auto_install: bool, cx: &mut Context<Self>) -> Self {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FIRST_CHECK).await;
            loop {
                if this.update(cx, |this, cx| this.check(cx)).is_err() {
                    break;
                }
                cx.background_executor().timer(CHECK_EVERY).await;
            }
        });
        Self {
            state: UpdateState::Idle,
            releases: Vec::new(),
            releases_error: None,
            loading: false,
            auto_install,
            staging,
            _timer: Some(timer),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.loading || matches!(self.state, UpdateState::Downloading { .. })
    }

    pub fn update_available(&self) -> bool {
        matches!(self.state, UpdateState::Available(_) | UpdateState::Ready(_))
    }

    /// Fetches releases (also refreshing the changelog) and acts on a newer one.
    pub fn check(&mut self, cx: &mut Context<Self>) {
        if self.is_busy() || matches!(self.state, UpdateState::Ready(_)) {
            return;
        }
        self.loading = true;
        if !matches!(self.state, UpdateState::Available(_)) {
            self.state = UpdateState::Checking;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async { update::releases() }).await;
            this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok(list) => {
                        this.releases_error = None;
                        let newer = update::newer(&list);
                        this.releases = list;
                        match newer {
                            Some(r) => {
                                this.state = UpdateState::Available(r);
                                if this.auto_install {
                                    this.install(cx);
                                }
                            }
                            None => this.state = UpdateState::UpToDate,
                        }
                    }
                    Err(e) => {
                        log::warn!("update check: {e}");
                        this.releases_error = Some(e.clone());
                        this.state = UpdateState::Failed(e);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Downloads, verifies and swaps in the available update.
    pub fn install(&mut self, cx: &mut Context<Self>) {
        let UpdateState::Available(release) = self.state.clone() else { return };
        let version = release.version;
        self.state = UpdateState::Downloading { version, progress: 0.0 };
        cx.notify();

        // The job reports progress through an atomic; u32::MAX marks "finished".
        let progress = Arc::new(AtomicU32::new(0));
        let staging = self.staging.clone();
        let p = progress.clone();
        let job = cx.background_executor().spawn(async move {
            let result = update::install(&release, &staging, &|f| p.store(f.to_bits(), Ordering::Relaxed));
            p.store(DONE, Ordering::Relaxed);
            result
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(150)).await;
                let bits = progress.load(Ordering::Relaxed);
                if bits == DONE {
                    break;
                }
                let alive = this.update(cx, |this, cx| {
                    if let UpdateState::Downloading { progress, .. } = &mut this.state {
                        *progress = f32::from_bits(bits);
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
            let result = job.await;
            this.update(cx, |this, cx| {
                this.state = match result {
                    Ok(()) => {
                        log::info!("update {version} installed");
                        UpdateState::Ready(version)
                    }
                    Err(e) => {
                        log::warn!("update install: {e}");
                        UpdateState::Failed(e)
                    }
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
