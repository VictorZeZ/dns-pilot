//! Where the update stands. Every step past the check is started by the user.
use crate::domain::Progress;
use crate::journal;
use crate::update::{self, Download, DownloadEvent, Installer, Release};
use eframe::egui;
use std::sync::mpsc::{self, TryRecvError};

pub enum UpdateStatus {
    Idle,
    Checking(mpsc::Receiver<Result<Option<Release>, String>>),
    UpToDate,
    Available(Release),
    Downloading {
        release: Release,
        progress: Progress,
        download: Download,
    },
    Ready(Installer),
    CheckFailed,
    /// Keeps the release, so the download can be tried again.
    DownloadFailed(Release),
}

pub struct Updater {
    pub status: UpdateStatus,
}

impl Default for Updater {
    fn default() -> Self {
        Self {
            status: UpdateStatus::Idle,
        }
    }
}

impl Updater {
    /// The version waiting for the user's decision, if any.
    pub fn pending_version(&self) -> Option<&str> {
        match &self.status {
            UpdateStatus::Available(release) => Some(&release.version),
            UpdateStatus::Ready(installer) => Some(&installer.version),
            _ => None,
        }
    }

    pub(super) fn check(&mut self, ctx: &egui::Context) {
        if let Some(repo) = update::REPOSITORY {
            self.status = UpdateStatus::Checking(update::check(ctx.clone(), repo));
        }
    }

    pub(super) fn download(&mut self, ctx: &egui::Context) {
        let (UpdateStatus::Available(release) | UpdateStatus::DownloadFailed(release)) =
            &self.status
        else {
            return;
        };
        let release = release.clone();
        journal::add(format!("Downloading version {}", release.version));
        self.status = UpdateStatus::Downloading {
            download: update::download(ctx.clone(), release.clone()),
            release,
            progress: Progress::default(),
        };
    }

    pub(super) fn cancel(&mut self) {
        if let UpdateStatus::Downloading { release, .. } = &self.status {
            journal::add("Download cancelled");
            // Replacing the status drops the download, which stops it.
            self.status = UpdateStatus::Available(release.clone());
        }
    }

    pub(super) fn poll(&mut self) {
        let next = match &mut self.status {
            UpdateStatus::Checking(rx) => match rx.try_recv() {
                Ok(Ok(Some(release))) => {
                    journal::add(format!("Version {} is available", release.version));
                    UpdateStatus::Available(release)
                }
                Ok(Ok(None)) => {
                    journal::add("DNS Pilot is up to date");
                    UpdateStatus::UpToDate
                }
                Ok(Err(e)) => {
                    journal::add(format!("Update check failed: Error: {e}"));
                    UpdateStatus::CheckFailed
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => UpdateStatus::CheckFailed,
            },
            UpdateStatus::Downloading {
                release,
                progress,
                download,
            } => loop {
                match download.events.try_recv() {
                    Ok(DownloadEvent::Progress(latest)) => *progress = latest,
                    Ok(DownloadEvent::Done(Ok(installer))) => {
                        journal::add(format!("Version {} is ready", installer.version));
                        break UpdateStatus::Ready(installer);
                    }
                    Ok(DownloadEvent::Done(Err(e))) => {
                        journal::add(format!("Download failed: Error: {e}"));
                        break UpdateStatus::DownloadFailed(release.clone());
                    }
                    Err(TryRecvError::Empty) => return,
                    Err(TryRecvError::Disconnected) => {
                        break UpdateStatus::DownloadFailed(release.clone());
                    }
                }
            },
            _ => return,
        };
        self.status = next;
    }
}
