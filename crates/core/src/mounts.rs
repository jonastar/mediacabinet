//! Whether the server runs in a container, and which folders are mounted into
//! it, so picking a library folder can say that paths are the container's and
//! offer the mounted ones.

use std::path::Path;

use serde::Serialize;
use utoipa::ToSchema;

/// Filesystems a container brings itself; never media someone mounted.
const SYSTEM_FS: &[&str] = &[
    "autofs",
    "binfmt_misc",
    "bpf",
    "cgroup",
    "cgroup2",
    "configfs",
    "debugfs",
    "devpts",
    "devtmpfs",
    "fusectl",
    "hugetlbfs",
    "mqueue",
    "nsfs",
    "overlay",
    "proc",
    "pstore",
    "securityfs",
    "shm",
    "sysfs",
    "tmpfs",
    "tracefs",
];

/// Where a container keeps its own files, mounted or not.
const SYSTEM_DIRS: &[&str] = &["/proc", "/sys", "/dev", "/etc", "/run", "/var/run"];

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Mounts {
    /// Running in Docker, Podman or similar: the folders it sees are the
    /// container's, not the host's.
    pub container: bool,
    /// Folders mounted into the container from outside, for picking a library
    /// folder. Empty outside a container.
    pub folders: Vec<String>,
}

/// What this server sees. `own` is a folder of the server's own data, so the
/// volume holding it isn't offered as media.
pub fn detect(own: &Path) -> Mounts {
    let container = in_container();
    let folders = if container {
        std::fs::read_to_string("/proc/self/mountinfo")
            .map(|text| mounted_folders(&text, own))
            .unwrap_or_default()
            .into_iter()
            .filter(|f| Path::new(f).is_dir())
            .collect()
    } else {
        vec![]
    };
    Mounts { container, folders }
}

fn in_container() -> bool {
    if Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists() {
        return true;
    }
    std::fs::read_to_string("/proc/1/cgroup").is_ok_and(|text| {
        ["docker", "kubepods", "containerd", "libpod", "lxc"]
            .iter()
            .any(|word| text.contains(word))
    })
}

/// The mount points in `/proc/self/mountinfo` that look like folders someone
/// mounted in: not the root, not the container's own filesystems, and not the
/// volume holding `own`.
pub fn mounted_folders(mountinfo: &str, own: &Path) -> Vec<String> {
    let mut folders: Vec<String> = mountinfo
        .lines()
        .filter_map(|line| {
            let (fields, rest) = line.split_once(" - ")?;
            let point = unescape(fields.split(' ').nth(4)?);
            let fs = rest.split(' ').next()?;
            let system = SYSTEM_FS.contains(&fs)
                || point == "/"
                || SYSTEM_DIRS
                    .iter()
                    .any(|dir| Path::new(&point).starts_with(dir));
            (!system && !own.starts_with(&point)).then_some(point)
        })
        .collect();
    folders.sort();
    folders.dedup();
    folders
}

/// Mount points escape spaces and a few other bytes as `\NNN` (octal).
fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let code = bytes
            .get(i + 1..i + 4)
            .filter(|_| bytes[i] == b'\\')
            .and_then(|d| std::str::from_utf8(d).ok())
            .and_then(|d| u8::from_str_radix(d, 8).ok());
        match code {
            Some(byte) => {
                out.push(byte);
                i += 4;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUNTINFO: &str = "\
612 540 0:52 / / rw,relatime master:296 - overlay overlay rw,lowerdir=/x
613 612 0:55 / /proc rw,nosuid - proc proc rw
614 612 0:56 / /dev rw,nosuid - tmpfs tmpfs rw,size=65536k
620 612 8:1 /srv/cabinet /data rw,relatime - ext4 /dev/sda1 rw
621 612 8:17 /tank/tv /media/tv ro,relatime - ext4 /dev/sdb1 rw
622 612 8:17 /tank/home\\040videos /media/home\\040videos ro - ext4 /dev/sdb1 rw
623 612 0:40 /nas/movies /media/movies rw - nfs4 nas:/movies rw
624 612 8:1 /var/lib/docker/containers/abc/hostname /etc/hostname rw - ext4 /dev/sda1 rw
625 612 8:1 /var/lib/docker/volumes/updater /run/cabinet-updater rw - ext4 /dev/sda1 rw
626 612 0:57 / /sys ro - sysfs sysfs ro";

    #[test]
    fn mounted_media_is_found_and_the_rest_left_out() {
        let found = mounted_folders(MOUNTINFO, Path::new("/data/cache"));
        assert_eq!(found, ["/media/home videos", "/media/movies", "/media/tv"]);
    }
}
