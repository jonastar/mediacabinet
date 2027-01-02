//! Decides what a walk means for the files already known on a root.
//!
//! Pure apart from hashing, so it can be tested without a database. Each found
//! file is matched to an existing row, in order:
//!
//! 1. Same device and inode, with the same size and mtime: the same file, possibly
//!    renamed. Inode goes before path so that two swapped files keep their links.
//!    Rows can share an inode, from hard links or when a new file got a deleted
//!    one's, so those still at their path go first.
//! 2. Same path: the same file. If size or mtime changed, its content changed,
//!    unless it hashes the same as before (only touched).
//! 3. Same content hash as a row that wasn't found: moved, e.g. copied across
//!    devices and the original deleted.
//!
//! Anything left over is new. Known files that weren't found become missing.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;

use super::walk::{Found, Walk};

#[derive(Debug, Clone)]
pub struct Existing {
    pub id: i64,
    pub relative_path: String,
    pub size: i64,
    pub mtime: i64,
    pub device_id: Option<i64>,
    pub inode: Option<i64>,
    pub content_hash: Option<String>,
    /// `present`, `missing` or `ignored`. Removed rows are not loaded.
    pub status: String,
}

impl Existing {
    /// Whether it's `found` by inode, and unchanged.
    fn is_file(&self, found: &Found) -> bool {
        self.device_id.is_some()
            && self.inode.is_some()
            && (self.device_id, self.inode) == (found.device_id, found.inode)
            && (self.size, self.mtime) == (found.size, found.mtime)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum MatchKind {
    Same,
    Moved {
        from: String,
    },
    /// Same path, different content. Carries the new hash, if it could be read.
    Changed {
        hash: Option<String>,
    },
}

#[derive(Debug)]
pub struct Matched {
    pub id: i64,
    pub found: Found,
    pub kind: MatchKind,
    pub was_missing: bool,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub matched: Vec<Matched>,
    pub added: Vec<(Found, String)>,
    /// Rows that were present and weren't found: (id, relative path).
    pub missing: Vec<(i64, String)>,
    /// New files that couldn't be read for hashing; skipped until the next scan.
    pub unreadable_new: usize,
}

fn claim(
    plan: &mut Plan,
    unclaimed: &mut HashMap<i64, Existing>,
    id: i64,
    found: Found,
    kind: MatchKind,
) {
    let row = unclaimed.remove(&id).expect("claimed row is unclaimed");
    plan.matched.push(Matched {
        id,
        found,
        kind,
        was_missing: row.status == "missing",
    });
}

/// Calls `hashed(done, total)` as files without a known match are hashed.
pub fn plan(
    existing: Vec<Existing>,
    walk: Walk,
    root: &Path,
    hash: impl Fn(&Path) -> io::Result<String>,
    hashed: impl Fn(usize, usize),
) -> Plan {
    let mut plan = Plan::default();

    // Rows under unreadable folders are left exactly as they are.
    let mut unclaimed: HashMap<i64, Existing> = existing
        .into_iter()
        .filter(|row| !walk.is_unreadable(&row.relative_path))
        .map(|row| (row.id, row))
        .collect();
    // Rows that were there go before missing ones, then the newest.
    let mut rows: Vec<&Existing> = unclaimed.values().collect();
    rows.sort_by_key(|row| (row.status == "missing", Reverse(row.id)));
    let mut by_inode: HashMap<(i64, i64), Vec<i64>> = HashMap::new();
    let mut by_path: HashMap<String, i64> = HashMap::new();
    for row in rows {
        if let Some(key) = row.device_id.zip(row.inode) {
            by_inode.entry(key).or_default().push(row.id);
        }
        by_path.entry(row.relative_path.clone()).or_insert(row.id);
    }

    // 1. Inode, and the path too.
    let mut moved = Vec::new();
    for found in walk.files {
        let at_path = by_path
            .get(&found.relative_path)
            .and_then(|id| unclaimed.get(id))
            .filter(|row| row.is_file(&found))
            .map(|row| row.id);
        match at_path {
            Some(id) => claim(&mut plan, &mut unclaimed, id, found, MatchKind::Same),
            None => moved.push(found),
        }
    }

    // Inode, somewhere else.
    let mut rest = Vec::new();
    for found in moved {
        let row = found
            .device_id
            .zip(found.inode)
            .and_then(|key| by_inode.get(&key))
            .into_iter()
            .flatten()
            .filter_map(|id| unclaimed.get(id))
            .find(|row| row.is_file(&found));
        match row {
            Some(row) => {
                let id = row.id;
                let kind = if row.relative_path == found.relative_path {
                    MatchKind::Same
                } else {
                    MatchKind::Moved {
                        from: row.relative_path.clone(),
                    }
                };
                claim(&mut plan, &mut unclaimed, id, found, kind);
            }
            None => {
                rest.push(found);
            }
        }
    }

    // 2. Path.
    let mut unmatched = Vec::new();
    for found in rest {
        let row = by_path
            .get(&found.relative_path)
            .and_then(|id| unclaimed.get(id));
        match row {
            Some(row) => {
                let id = row.id;
                let kind = if row.size == found.size && row.mtime == found.mtime {
                    MatchKind::Same
                } else {
                    let new = hash(&root.join(&found.relative_path)).ok();
                    // Only touched, e.g. written back from a backup: the same content.
                    if row.size == found.size && new.is_some() && new == row.content_hash {
                        MatchKind::Same
                    } else {
                        MatchKind::Changed { hash: new }
                    }
                };
                claim(&mut plan, &mut unclaimed, id, found, kind);
            }
            None => {
                unmatched.push(found);
            }
        }
    }

    // 3. Content hash, against rows that weren't found. Also hashes every new file.
    let mut by_hash: HashMap<String, Vec<i64>> = HashMap::new();
    for row in unclaimed.values() {
        if let Some(h) = &row.content_hash {
            by_hash.entry(h.clone()).or_default().push(row.id);
        }
    }
    let mut taken = HashSet::new();
    let total = unmatched.len();
    hashed(0, total);
    for (done, found) in unmatched.into_iter().enumerate() {
        hashed(done + 1, total);
        let Ok(h) = hash(&root.join(&found.relative_path)) else {
            plan.unreadable_new += 1;
            continue;
        };
        let row_id = by_hash
            .get(&h)
            .and_then(|ids| ids.iter().find(|id| !taken.contains(*id)))
            .copied();
        match row_id {
            Some(id) => {
                taken.insert(id);
                let from = unclaimed[&id].relative_path.clone();
                claim(
                    &mut plan,
                    &mut unclaimed,
                    id,
                    found,
                    MatchKind::Moved { from },
                );
            }
            None => {
                plan.added.push((found, h));
            }
        }
    }

    // 4. Known files not found. Ignored rows keep their status.
    plan.missing = unclaimed
        .into_values()
        .filter(|row| row.status == "present")
        .map(|row| (row.id, row.relative_path))
        .collect();
    plan.missing.sort();
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(path: &str, inode: i64, size: i64) -> Found {
        Found {
            relative_path: path.into(),
            size,
            mtime: 100,
            device_id: Some(1),
            inode: Some(inode),
        }
    }

    fn row(id: i64, path: &str, inode: i64, size: i64, hash: &str) -> Existing {
        Existing {
            id,
            relative_path: path.into(),
            size,
            mtime: 100,
            device_id: Some(1),
            inode: Some(inode),
            content_hash: Some(hash.into()),
            status: "present".into(),
        }
    }

    /// Hashes by file name, so tests control which files "have the same content".
    fn hash_by_name(path: &Path) -> io::Result<String> {
        let name = path.file_stem().unwrap().to_str().unwrap();
        Ok(name.trim_end_matches("-copy").to_string())
    }

    fn walk(files: Vec<Found>) -> Walk {
        Walk {
            files,
            ..Walk::default()
        }
    }

    fn kind_of(plan: &Plan, id: i64) -> &MatchKind {
        &plan.matched.iter().find(|m| m.id == id).unwrap().kind
    }

    #[test]
    fn swapped_files_follow_their_inode() {
        let existing = vec![row(1, "e01.mkv", 10, 5, "a"), row(2, "e02.mkv", 20, 6, "b")];
        let found = vec![found("e01.mkv", 20, 6), found("e02.mkv", 10, 5)];
        let plan = plan(
            existing,
            walk(found),
            Path::new("/"),
            hash_by_name,
            |_, _| (),
        );
        assert_eq!(
            kind_of(&plan, 1),
            &MatchKind::Moved {
                from: "e01.mkv".into()
            }
        );
        assert_eq!(
            plan.matched
                .iter()
                .find(|m| m.id == 1)
                .unwrap()
                .found
                .relative_path,
            "e02.mkv"
        );
        assert!(plan.added.is_empty() && plan.missing.is_empty());
    }

    /// Many times, as what's picked mustn't depend on the order of a map.
    #[test]
    fn files_that_share_an_inode_keep_their_rows() {
        for _ in 0..50 {
            // e02 was deleted, and e03 got its inode before a scan noticed.
            let existing = vec![row(2, "e02.mkv", 20, 5, "b"), row(3, "e03.mkv", 20, 5, "c")];
            let plan = plan(
                existing,
                walk(vec![found("e03.mkv", 20, 5)]),
                Path::new("/"),
                hash_by_name,
                |_, _| (),
            );
            assert_eq!(kind_of(&plan, 3), &MatchKind::Same);
            assert_eq!(plan.missing, [(2, "e02.mkv".to_string())]);
        }
        for _ in 0..50 {
            // Hard links to one file, the first of them new.
            let existing = vec![row(1, "b.mkv", 10, 5, "b"), row(2, "c.mkv", 10, 5, "b")];
            let files = ["a.mkv", "b.mkv", "c.mkv"];
            let plan = plan(
                existing,
                walk(files.map(|f| found(f, 10, 5)).into()),
                Path::new("/"),
                hash_by_name,
                |_, _| (),
            );
            assert_eq!(kind_of(&plan, 1), &MatchKind::Same);
            assert_eq!(kind_of(&plan, 2), &MatchKind::Same);
            assert_eq!(plan.added[0].0.relative_path, "a.mkv");
        }
    }

    #[test]
    fn a_path_is_its_present_rows() {
        for _ in 0..50 {
            let gone = Existing {
                status: "missing".into(),
                ..row(1, "e01.mkv", 10, 5, "a")
            };
            let plan = plan(
                vec![gone, row(4, "e01.mkv", 11, 6, "b")],
                walk(vec![found("e01.mkv", 12, 7)]),
                Path::new("/"),
                hash_by_name,
                |_, _| (),
            );
            assert!(matches!(kind_of(&plan, 4), MatchKind::Changed { .. }));
            assert!(plan.missing.is_empty());
        }
    }

    #[test]
    fn same_path_with_new_content_is_changed() {
        let existing = vec![row(1, "e01.mkv", 10, 5, "old")];
        let plan = plan(
            existing,
            walk(vec![found("e01.mkv", 11, 9)]),
            Path::new("/"),
            hash_by_name,
            |_, _| (),
        );
        assert_eq!(
            kind_of(&plan, 1),
            &MatchKind::Changed {
                hash: Some("e01".into())
            }
        );
    }

    #[test]
    fn same_path_written_back_with_the_same_content_is_the_same() {
        let existing = vec![row(1, "e01.mkv", 10, 5, "e01")];
        let touched = Found {
            mtime: 200,
            ..found("e01.mkv", 11, 5)
        };
        let plan = plan(
            existing,
            walk(vec![touched]),
            Path::new("/"),
            hash_by_name,
            |_, _| (),
        );
        assert_eq!(kind_of(&plan, 1), &MatchKind::Same);
    }

    #[test]
    fn same_path_and_size_with_new_content_is_changed() {
        let existing = vec![row(1, "e01.mkv", 10, 5, "old")];
        let touched = Found {
            mtime: 200,
            ..found("e01.mkv", 10, 5)
        };
        let plan = plan(
            existing,
            walk(vec![touched]),
            Path::new("/"),
            hash_by_name,
            |_, _| (),
        );
        assert_eq!(
            kind_of(&plan, 1),
            &MatchKind::Changed {
                hash: Some("e01".into())
            }
        );
    }

    #[test]
    fn copied_across_devices_matches_by_hash() {
        let existing = vec![row(1, "old/e01.mkv", 10, 5, "e01")];
        let plan = plan(
            existing,
            walk(vec![found("new/e01.mkv", 99, 5)]),
            Path::new("/"),
            hash_by_name,
            |_, _| (),
        );
        assert_eq!(
            kind_of(&plan, 1),
            &MatchKind::Moved {
                from: "old/e01.mkv".into()
            }
        );
    }

    #[test]
    fn a_copy_of_a_present_file_is_new() {
        let existing = vec![row(1, "e01.mkv", 10, 5, "e01")];
        let found = vec![found("e01.mkv", 10, 5), found("e01-copy.mkv", 11, 5)];
        let plan = plan(
            existing,
            walk(found),
            Path::new("/"),
            hash_by_name,
            |_, _| (),
        );
        assert_eq!(kind_of(&plan, 1), &MatchKind::Same);
        assert_eq!(plan.added.len(), 1);
    }

    #[test]
    fn unreadable_folders_mark_nothing_missing() {
        let existing = vec![
            row(1, "locked/e01.mkv", 10, 5, "a"),
            row(2, "open/e02.mkv", 20, 5, "b"),
        ];
        let walk = Walk {
            unreadable: vec!["locked".into()],
            ..Walk::default()
        };
        let plan = plan(existing, walk, Path::new("/"), hash_by_name, |_, _| ());
        assert_eq!(plan.missing, vec![(2, "open/e02.mkv".into())]);
    }

    #[test]
    fn ignored_files_are_never_marked_missing() {
        let mut ignored = row(1, "sample.mkv", 10, 5, "a");
        ignored.status = "ignored".into();
        let plan = plan(
            vec![ignored],
            walk(vec![]),
            Path::new("/"),
            hash_by_name,
            |_, _| (),
        );
        assert!(plan.missing.is_empty());
    }
}
