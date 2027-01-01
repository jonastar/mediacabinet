//! Where things are on the server's disks is for admins. Other users get the
//! same responses with absolute paths blanked: paths relative to a library's
//! folders stay, as they only say how a library is laid out.
//!
//! Fields are blanked rather than left out, as apps already in use expect them.

use crate::acquisition::{Acquisition, AcquisitionState};
use crate::catalog::movies::MovieDetail;
use crate::catalog::{Attention, Episode, EpisodeList, Home, LinkedFile, Location, SeriesDetail};
use crate::library::{Library, Root, ScanRun};
use crate::refs::ItemView;
use crate::wanted::WantedPage;

pub trait HideServerPaths {
    fn hide_server_paths(&mut self);
}

impl<T: HideServerPaths> HideServerPaths for Vec<T> {
    fn hide_server_paths(&mut self) {
        for item in self {
            item.hide_server_paths();
        }
    }
}

impl<T: HideServerPaths> HideServerPaths for Option<T> {
    fn hide_server_paths(&mut self) {
        if let Some(item) = self {
            item.hide_server_paths();
        }
    }
}

impl HideServerPaths for LinkedFile {
    fn hide_server_paths(&mut self) {
        self.root_path.clear();
    }
}

/// Why getting something failed can name files.
impl HideServerPaths for Acquisition {
    fn hide_server_paths(&mut self) {
        if self.state == AcquisitionState::Failed {
            self.message = None;
        }
    }
}

impl HideServerPaths for Location {
    fn hide_server_paths(&mut self) {
        self.root_path.clear();
    }
}

impl HideServerPaths for SeriesDetail {
    fn hide_server_paths(&mut self) {
        self.locations.hide_server_paths();
    }
}

impl HideServerPaths for Episode {
    fn hide_server_paths(&mut self) {
        self.files.hide_server_paths();
        self.acquisitions.hide_server_paths();
    }
}

impl HideServerPaths for EpisodeList {
    fn hide_server_paths(&mut self) {
        self.entries.hide_server_paths();
    }
}

impl HideServerPaths for MovieDetail {
    fn hide_server_paths(&mut self) {
        self.files.hide_server_paths();
        self.acquisitions.hide_server_paths();
    }
}

impl HideServerPaths for ItemView {
    fn hide_server_paths(&mut self) {
        self.files.hide_server_paths();
        self.acquisitions.hide_server_paths();
    }
}

impl HideServerPaths for WantedPage {
    fn hide_server_paths(&mut self) {
        for item in &mut self.items {
            item.acquisitions.hide_server_paths();
        }
    }
}

impl HideServerPaths for Attention {
    fn hide_server_paths(&mut self) {
        self.offline_roots.clear();
    }
}

impl HideServerPaths for Home {
    fn hide_server_paths(&mut self) {
        self.attention.hide_server_paths();
    }
}

/// A scan's report and error can name files.
impl HideServerPaths for ScanRun {
    fn hide_server_paths(&mut self) {
        self.report = None;
        self.error = None;
    }
}

impl HideServerPaths for Root {
    fn hide_server_paths(&mut self) {
        self.path.clear();
        self.last_scan.hide_server_paths();
    }
}

impl HideServerPaths for Library {
    fn hide_server_paths(&mut self) {
        self.inbox_path = None;
        self.roots.hide_server_paths();
        self.last_refresh.hide_server_paths();
    }
}
