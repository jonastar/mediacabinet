//! Browsing the server's files, for picking a library folder, an inbox, or a
//! folder or video to import: a folder's contents with the library folders and
//! inboxes in it marked, and places to start from (mounted volumes, disks,
//! home, and the libraries' own folders). Only for admins.

use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use sqlx::SqlitePool;
use utoipa::ToSchema;

use crate::mounts;

/// At most this many entries are listed.
const MAX_ENTRIES: usize = 2000;

#[derive(Debug, thiserror::Error)]
pub enum BrowseError {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

/// A library folder or an inbox.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct PathMark {
    /// `library_folder` or `inbox`.
    pub kind: String,
    pub path: String,
    pub library_id: i64,
    pub library_name: String,
    /// A read-only library folder.
    pub read_only: bool,
}

/// One part of a path, for a breadcrumb: its name and the full path up to it.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct PathCrumb {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct PathEntry {
    pub name: String,
    /// Absolute.
    pub path: String,
    /// `folder` or `video`.
    pub kind: String,
    /// Videos only.
    pub size: Option<i64>,
    /// The library folder or inbox this is.
    pub mark: Option<PathMark>,
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct FolderListing {
    /// Absolute, with links resolved.
    pub path: String,
    pub parent: Option<String>,
    /// The path from the top, each part with its full path.
    pub crumbs: Vec<PathCrumb>,
    /// Folders, then videos when asked for, by name. Hidden ones are left out.
    pub entries: Vec<PathEntry>,
    /// More entries than are listed.
    pub truncated: bool,
    /// The library folder or inbox the folder is, or is inside.
    pub within: Option<PathMark>,
}

fn invalid<T>(m: impl Into<String>) -> Result<T, BrowseError> {
    Err(BrowseError::Invalid(m.into()))
}

/// Every library folder and inbox.
pub async fn marks(pool: &SqlitePool) -> Result<Vec<PathMark>, sqlx::Error> {
    let rows: Vec<(String, String, i64, String, bool)> = sqlx::query_as(
        "SELECT 'library_folder', r.path, l.id, l.name, r.read_only
         FROM library_root r JOIN library l ON l.id = r.library_id
         UNION ALL
         SELECT 'inbox', inbox_path, id, name, 0 FROM library WHERE inbox_path IS NOT NULL
         ORDER BY 4 COLLATE NOCASE, 2",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(kind, path, library_id, library_name, read_only)| PathMark {
                kind,
                path,
                library_id,
                library_name,
                read_only,
            },
        )
        .collect())
}

/// The path from the top, each part with its full path: `/`, `/media`,
/// `/media/tv`; on Windows `C:\`, `C:\Media`.
pub fn crumbs(path: &Path) -> Vec<PathCrumb> {
    let mut so_far = PathBuf::new();
    let mut out = Vec::new();
    for part in path.components() {
        so_far.push(part.as_os_str());
        let name = match part {
            Component::RootDir if !out.is_empty() => continue,
            Component::RootDir => std::path::MAIN_SEPARATOR_STR.to_string(),
            Component::Prefix(p) => {
                // `C:` with the root that follows it, as one part.
                so_far.push(std::path::MAIN_SEPARATOR_STR);
                format!(
                    "{}{}",
                    p.as_os_str().to_string_lossy(),
                    std::path::MAIN_SEPARATOR
                )
            }
            other => other.as_os_str().to_string_lossy().into_owned(),
        };
        out.push(PathCrumb {
            name,
            path: so_far.to_string_lossy().into_owned(),
        });
    }
    out
}

#[cfg(windows)]
const FULL_PATH: &str = "Use a full path, such as C:\\Media.";
#[cfg(not(windows))]
const FULL_PATH: &str = "Use a full path, starting with /.";

/// What's in a server folder: its subfolders, and its videos if `videos`.
pub async fn list(
    pool: &SqlitePool,
    path: &str,
    videos: bool,
) -> Result<FolderListing, BrowseError> {
    let path = path.trim();
    let path = if path.is_empty() {
        std::path::MAIN_SEPARATOR_STR
    } else {
        path
    };
    if !Path::new(path).is_absolute() && path != std::path::MAIN_SEPARATOR_STR {
        return invalid(FULL_PATH);
    }
    let dir = crate::scan::canonical(Path::new(path))
        .await
        .map_err(|e| BrowseError::Invalid(format!("Can't open {path}: {e}")))?;
    if !dir.is_dir() {
        return invalid(format!("{} isn't a folder.", dir.display()));
    }
    let marks = marks(pool).await?;
    let walk_dir = dir.clone();
    let (mut entries, truncated) = tokio::task::spawn_blocking(move || read(&walk_dir, videos))
        .await
        .map_err(|e| BrowseError::Invalid(e.to_string()))?
        .map_err(|e| BrowseError::Invalid(format!("Can't open {}: {e}", dir.display())))?;
    for e in &mut entries {
        e.mark = marks
            .iter()
            .find(|m| Path::new(&m.path) == Path::new(&e.path))
            .cloned();
    }
    let within = marks
        .iter()
        .filter(|m| dir.starts_with(&m.path))
        .max_by_key(|m| m.path.len())
        .cloned();
    Ok(FolderListing {
        crumbs: crumbs(&dir),
        parent: dir.parent().map(|p| p.to_string_lossy().into_owned()),
        path: dir.to_string_lossy().into_owned(),
        entries,
        truncated,
        within,
    })
}

fn read(dir: &Path, videos: bool) -> std::io::Result<(Vec<PathEntry>, bool)> {
    let mut folders = Vec::new();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        // Follows links, so a linked folder is a folder.
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let full = path.to_string_lossy().into_owned();
        if meta.is_dir() {
            folders.push(PathEntry {
                name,
                path: full,
                kind: "folder".into(),
                size: None,
                mark: None,
            });
        } else if videos && meta.is_file() && crate::scan::is_video(&path) {
            files.push(PathEntry {
                name,
                path: full,
                kind: "video".into(),
                size: Some(meta.len() as i64),
                mark: None,
            });
        }
    }
    folders.sort_by_key(|e| e.name.to_lowercase());
    files.sort_by_key(|e| e.name.to_lowercase());
    folders.extend(files);
    let truncated = folders.len() > MAX_ENTRIES;
    folders.truncate(MAX_ENTRIES);
    Ok((folders, truncated))
}

/// Somewhere to start browsing.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Place {
    pub path: String,
    /// What to call it: the folder's or disk's name, the library's.
    pub name: String,
    /// `volume` (mounted into the container), `disk`, `home`, `root`,
    /// `library_folder` or `inbox`.
    pub kind: String,
    /// Bytes on its disk, and free, when known.
    pub total: Option<u64>,
    pub free: Option<u64>,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Places {
    /// Running in Docker, Podman or similar: the folders it sees are the
    /// container's, not the host's.
    pub container: bool,
    pub places: Vec<Place>,
}

/// Mount points of the host's own that hold no media.
const SYSTEM_DIRS: &[&str] = &[
    "/boot",
    "/efi",
    "/snap",
    "/var/lib",
    "/var/snap",
    "/run",
    "/sys",
    "/proc",
    "/dev",
    "/usr",
    "/etc",
    "/nix",
];
const SYSTEM_FS: &[&str] = &[
    "squashfs", "tmpfs", "overlay", "devtmpfs", "efivarfs", "vfat",
];

/// Places to start from. `own` is a folder of the server's own data, so a
/// volume holding only that isn't offered.
pub async fn places(pool: &SqlitePool, own: PathBuf) -> Result<Places, sqlx::Error> {
    let marks = marks(pool).await?;
    let disks = tokio::task::spawn_blocking(move || {
        let found = mounts::detect(&own);
        (found, disk_list())
    })
    .await
    .unwrap_or_else(|_| {
        (
            mounts::Mounts {
                container: false,
                folders: vec![],
            },
            vec![],
        )
    });
    let (found, disks) = disks;
    // The space on the disk holding a path: the disk mounted deepest above it.
    let space = |path: &str| {
        disks
            .iter()
            .filter(|d| Path::new(path).starts_with(&d.path))
            .max_by_key(|d| d.path.len())
            .map(|d| (d.total, d.free))
    };
    let mut places = Vec::new();
    let mut add = |path: String, name: String, kind: &str, read_only: bool| {
        let (total, free) = space(&path).unzip();
        places.push(Place {
            name,
            kind: kind.into(),
            total,
            free,
            read_only,
            path,
        });
    };
    if found.container {
        for folder in found.folders {
            let name = name_of(&folder);
            add(folder, name, "volume", false);
        }
        add("/".into(), "Container root".into(), "root", false);
    } else {
        // Every disk but the one the system runs from, which is the root.
        for d in disks.iter().filter(|d| d.path != "/") {
            add(d.path.clone(), d.name(), "disk", d.read_only);
        }
        if let Some(home) = home() {
            add(home, "Home".into(), "home", false);
        }
        if !cfg!(windows) {
            add("/".into(), "Root".into(), "root", false);
        }
    }
    for m in marks {
        let name = m.library_name.clone();
        add(m.path, name, &m.kind, m.read_only);
    }
    Ok(Places {
        container: found.container,
        places,
    })
}

fn name_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

fn home() -> Option<String> {
    let var = if cfg!(windows) {
        "USERPROFILE"
    } else {
        "HOME"
    };
    std::env::var(var)
        .ok()
        .filter(|h| !h.is_empty() && h != "/" && Path::new(h).is_dir())
}

struct Disk {
    path: String,
    label: String,
    total: u64,
    free: u64,
    read_only: bool,
}

impl Disk {
    fn name(&self) -> String {
        if self.label.is_empty() || self.label.starts_with("/dev/") {
            name_of(&self.path)
        } else {
            self.label.clone()
        }
    }
}

/// The disks mounted on this machine that could hold media, deepest last.
fn disk_list() -> Vec<Disk> {
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    let mut out: Vec<Disk> = disks
        .iter()
        .filter_map(|d| {
            let path = d.mount_point().to_string_lossy().into_owned();
            let fs = d.file_system().to_string_lossy().to_lowercase();
            let system = SYSTEM_FS.contains(&fs.as_str())
                || (path != "/" && SYSTEM_DIRS.iter().any(|s| Path::new(&path).starts_with(s)));
            (!system).then(|| Disk {
                label: d.name().to_string_lossy().into_owned(),
                total: d.total_space(),
                free: d.available_space(),
                read_only: d.is_read_only(),
                path,
            })
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup_by(|a, b| a.path == b.path);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn crumbs_give_each_part_its_full_path() {
        let c = crumbs(Path::new("/media/tv shows/Night Harbor"));
        let parts: Vec<(&str, &str)> = c
            .iter()
            .map(|c| (c.name.as_str(), c.path.as_str()))
            .collect();
        assert_eq!(
            parts,
            [
                ("/", "/"),
                ("media", "/media"),
                ("tv shows", "/media/tv shows"),
                ("Night Harbor", "/media/tv shows/Night Harbor"),
            ]
        );
    }
}
