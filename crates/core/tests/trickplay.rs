//! The trickplay task: sheets of preview frames from real clips, keyframes
//! for files without an index, the setting, and files that fail.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use cabinet_core::library::{self, NewRoot};
use cabinet_core::scan::ScanService;
use cabinet_core::server_settings::{self, Changes};
use cabinet_core::tasks::{Kind, Scope, Services, Tasks, Trigger};
use cabinet_core::thumbnails::Thumbnailer;
use cabinet_core::trickplay::{self, Trickplayer};
use sqlx::SqlitePool;
use tempfile::TempDir;

fn has_ffmpeg() -> bool {
    let ok = |program: &str| {
        std::process::Command::new(program)
            .arg("-version")
            .output()
            .is_ok_and(|o| o.status.success())
    };
    ok("ffmpeg") && ok("ffprobe")
}

/// A 35-second test pattern with a keyframe every 4 seconds; MPEG-TS when the
/// name ends in `.ts`.
fn make_clip(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let status = std::process::Command::new("ffmpeg")
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"])
        .args([
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=24:duration=35",
        ])
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
        ])
        .args(["-x264-params", "keyint=96:min-keyint=96:scenecut=0"])
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success());
}

/// Width and height of an image, by ffprobe.
fn image_size(path: &Path) -> (i64, i64) {
    let out = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let (w, h) = text.trim().split_once(',').unwrap();
    (w.parse().unwrap(), h.parse().unwrap())
}

struct Fixture {
    dir: TempDir,
    pool: SqlitePool,
    library: i64,
    root: i64,
    media: PathBuf,
}

impl Fixture {
    async fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
            .await
            .unwrap();
        let media = dir.path().join("media");
        fs::create_dir_all(&media).unwrap();
        let library = library::create(&pool, "Clips", "folders").await.unwrap().id;
        let root = library::add_root(
            &pool,
            library,
            NewRoot {
                path: media.to_str().unwrap(),
                read_only: true,
                layout_template: "{video}",
                new_items: false,
            },
        )
        .await
        .unwrap()
        .id;
        Fixture {
            dir,
            pool,
            library,
            root,
            media,
        }
    }

    fn trickplayer(&self) -> Trickplayer {
        Trickplayer {
            ffmpeg: "ffmpeg".into(),
            dir: self.dir.path().join("trickplay"),
        }
    }

    /// Finds and links the clips and reads their index, without a trickplayer
    /// so nothing else starts.
    async fn scan(&self) {
        let tasks = Tasks::new(self.pool.clone(), Services::default());
        let scans = ScanService::new(tasks.clone());
        scans.request(self.root, Trigger::Manual).await.unwrap();
        scans.wait_idle(self.root).await;
        tasks.wait_idle(Kind::Index, Scope::Root(self.root)).await;
    }

    async fn run(&self, trigger: Trigger) -> Tasks {
        let tasks = Tasks::new(
            self.pool.clone(),
            Services {
                trickplayer: Some(self.trickplayer()),
                ..Services::default()
            },
        );
        let scope = Scope::Library(self.library);
        tasks
            .request(Kind::Trickplay, scope, trigger)
            .await
            .unwrap();
        tasks.wait_idle(Kind::Trickplay, scope).await;
        tasks
    }

    /// The latest trickplay task: state, outcome, error.
    async fn last(&self) -> (String, serde_json::Value, Option<String>) {
        let (state, outcome, error): (String, Option<String>, Option<String>) = sqlx::query_as(
            "SELECT state, outcome, error FROM task WHERE kind = 'trickplay' ORDER BY id DESC",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let outcome = outcome.map_or(serde_json::Value::Null, |o| {
            serde_json::from_str(&o).unwrap()
        });
        (state, outcome, error)
    }

    async fn file_id(&self, name: &str) -> i64 {
        sqlx::query_scalar("SELECT id FROM media_file WHERE relative_path = ?")
            .bind(name)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// The file's stored keyframes in seconds, and whether they were decoded.
    async fn keyframes(&self, file: i64) -> Option<(Vec<f64>, bool)> {
        let row: Option<(Vec<u8>, bool)> =
            sqlx::query_as("SELECT times, decoded FROM media_keyframes WHERE file_id = ?")
                .bind(file)
                .fetch_optional(&self.pool)
                .await
                .unwrap();
        row.map(|(times, decoded)| (cabinet_core::index::keyframes::decode(&times), decoded))
    }
}

#[tokio::test]
async fn makes_sheets_once_and_again_when_the_file_changes() {
    if !has_ffmpeg() {
        eprintln!("skipping: ffmpeg not installed");
        return;
    }
    let f = Fixture::new().await;
    make_clip(&f.media.join("clip.mp4"));
    f.scan().await;
    let file = f.file_id("clip.mp4").await;
    assert!(trickplay::has_work(&f.pool, f.library).await.unwrap());
    assert_eq!(trickplay::for_file(&f.pool, file).await.unwrap(), None);

    f.run(Trigger::Added).await;
    let (state, outcome, error) = f.last().await;
    assert_eq!((state.as_str(), error), ("ok", None));
    assert_eq!(outcome["made"], 1);

    let made = trickplay::for_file(&f.pool, file).await.unwrap().unwrap();
    // A frame at 0, 10, 20 and 30 seconds, 320 wide in the clip's shape.
    assert_eq!(
        (made.interval_seconds, made.width, made.height, made.frames),
        (10.0, 320, 180, 4)
    );
    assert_eq!((made.columns, made.rows), (10, 10));
    assert!(
        made.url
            .starts_with(&format!("/api/files/{file}/trickplay/{{n}}.jpg?v="))
    );
    let sheet = f.trickplayer().sheet(file, 0);
    assert_eq!(image_size(&sheet), (3200, 1800));
    assert!(!f.trickplayer().sheet(file, 1).exists());
    // Nothing half-made is left behind.
    let names: Vec<_> = fs::read_dir(f.dir.path().join("trickplay"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, [file.to_string()]);
    assert!(!trickplay::has_work(&f.pool, f.library).await.unwrap());
    // The MP4's own index stays: decoded keyframes are only for files without one.
    assert_eq!(
        f.keyframes(file).await.map(|(_, decoded)| decoded),
        Some(false)
    );

    // The file changes: it's due again.
    sqlx::query("UPDATE media_file SET mtime = mtime + 1 WHERE id = ?")
        .bind(file)
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(trickplay::has_work(&f.pool, f.library).await.unwrap());
    f.run(Trigger::Added).await;
    let again = trickplay::for_file(&f.pool, file).await.unwrap().unwrap();
    assert_eq!(again.frames, 4);
    assert!(sheet.exists());
}

#[tokio::test]
async fn a_damaged_duration_is_not_believed() {
    if !has_ffmpeg() {
        eprintln!("skipping: ffmpeg not installed");
        return;
    }
    let f = Fixture::new().await;
    let clip = f.media.join("clip.mkv");
    make_clip(&clip);
    // The Duration element: its ID, its length (8 bytes), and milliseconds as a
    // float. Damaged, it can say anything: here, over a million years.
    let mut bytes = fs::read(&clip).unwrap();
    let id = [0x44, 0x89, 0x88];
    let at = bytes.windows(3).position(|w| w == id).unwrap() + id.len();
    bytes[at..at + 8].copy_from_slice(&5e16_f64.to_be_bytes());
    fs::write(&clip, bytes).unwrap();

    f.scan().await;
    let file = f.file_id("clip.mkv").await;
    let duration: Option<f64> =
        sqlx::query_scalar("SELECT duration_seconds FROM media_file WHERE id = ?")
            .bind(file)
            .fetch_one(&f.pool)
            .await
            .unwrap();
    assert_eq!(duration, None);
    f.run(Trigger::Added).await;
    let made = trickplay::for_file(&f.pool, file).await.unwrap().unwrap();
    assert_eq!(made.frames, 4);

    // One stored before the probe checked them.
    sqlx::query("UPDATE media_file SET duration_seconds = 5e13, mtime = mtime + 1 WHERE id = ?")
        .bind(file)
        .execute(&f.pool)
        .await
        .unwrap();
    f.run(Trigger::Added).await;
    let (state, _, error) = f.last().await;
    assert_eq!((state.as_str(), error), ("ok", None));
    let made = trickplay::for_file(&f.pool, file).await.unwrap().unwrap();
    assert_eq!(made.frames, 4);
}

#[tokio::test]
async fn keeps_the_keyframes_of_files_without_an_index() {
    if !has_ffmpeg() {
        eprintln!("skipping: ffmpeg not installed");
        return;
    }
    let f = Fixture::new().await;
    make_clip(&f.media.join("clip.ts"));
    f.scan().await;
    let file = f.file_id("clip.ts").await;
    assert_eq!(f.keyframes(file).await, None, "TS has no index to read");

    f.run(Trigger::Added).await;
    assert_eq!(f.last().await.0, "ok");
    let (times, decoded) = f.keyframes(file).await.unwrap();
    assert!(decoded);
    // Every 4 seconds, on the file's own timeline (MPEG-TS starts at 1.4 s).
    let start = times[0];
    let gaps: Vec<f64> = times
        .windows(2)
        .map(|w| ((w[1] - w[0]) * 1000.0).round())
        .collect();
    assert_eq!(times.len(), 9, "{times:?}");
    assert!(gaps.iter().all(|g| *g == 4000.0), "{times:?}");
    assert!(start > 0.0, "{times:?}");

    // The index reading the file again finds no index, and leaves them.
    sqlx::query("UPDATE media_file SET index_version = 0 WHERE id = ?")
        .bind(file)
        .execute(&f.pool)
        .await
        .unwrap();
    cabinet_core::index::index_root(&f.pool, f.root, |_, _| {}, || false)
        .await
        .unwrap();
    assert_eq!(f.keyframes(file).await.map(|(t, _)| t), Some(times));
}

#[tokio::test]
async fn does_nothing_when_turned_off() {
    if !has_ffmpeg() {
        eprintln!("skipping: ffmpeg not installed");
        return;
    }
    let f = Fixture::new().await;
    make_clip(&f.media.join("clip.mp4"));
    f.scan().await;
    server_settings::update(
        &f.pool,
        &Changes {
            trickplay: Some(false),
            ..Changes::default()
        },
        0,
    )
    .await
    .unwrap();
    assert!(!trickplay::enabled(&f.pool).await.unwrap());

    // Nothing asks for it...
    let tasks = Tasks::new(
        f.pool.clone(),
        Services {
            trickplayer: Some(f.trickplayer()),
            ..Services::default()
        },
    );
    trickplay::request_due(&tasks, None, Trigger::Added).await;
    assert!(
        tasks
            .running(Kind::Trickplay, Scope::Library(f.library))
            .is_none()
    );
    // ...and a run asked for anyway stops.
    f.run(Trigger::Manual).await;
    let (state, _, error) = f.last().await;
    assert_eq!(state, "cancelled");
    assert!(error.unwrap().contains("turned off"));
    assert!(trickplay::has_work(&f.pool, f.library).await.unwrap());
}

#[tokio::test]
async fn a_file_that_fails_is_marked_and_skipped_until_asked() {
    if !has_ffmpeg() {
        eprintln!("skipping: ffmpeg not installed");
        return;
    }
    let f = Fixture::new().await;
    make_clip(&f.media.join("clip.mp4"));
    f.scan().await;
    let file = f.file_id("clip.mp4").await;
    // The file breaks after the scan probed it.
    fs::write(f.media.join("clip.mp4"), b"not a video").unwrap();

    f.run(Trigger::Added).await;
    let (state, outcome, error) = f.last().await;
    assert_eq!(state, "ok");
    assert_eq!(outcome["failed"], 1);
    assert!(error.unwrap().contains("1 of 1"));
    assert_eq!(trickplay::for_file(&f.pool, file).await.unwrap(), None);
    assert!(!f.trickplayer().sheet(file, 0).exists());
    let leftovers = fs::read_dir(f.dir.path().join("trickplay"))
        .unwrap()
        .count();
    assert_eq!(leftovers, 0);
    // Skipped until it changes, or someone asks by hand.
    assert!(!trickplay::has_work(&f.pool, f.library).await.unwrap());
    f.run(Trigger::Manual).await;
    assert_eq!(f.last().await.1["failed"], 1);
}

#[tokio::test]
async fn gives_way_to_more_important_tasks_between_files() {
    if !has_ffmpeg() {
        eprintln!("skipping: ffmpeg not installed");
        return;
    }
    let f = Fixture::new().await;
    for name in ["a.mp4", "b.mp4", "c.mp4", "gone.mp4"] {
        make_clip(&f.media.join(name));
    }
    f.scan().await;
    // Playback holds it before its first file, with the lane taken.
    let busy = Arc::new(AtomicBool::new(true));
    let transcoding = busy.clone();
    let tasks = Tasks::new(
        f.pool.clone(),
        Services {
            trickplayer: Some(f.trickplayer()),
            thumbnailer: Some(Thumbnailer {
                ffmpeg: "ffmpeg".into(),
                dir: f.dir.path().join("thumbnails"),
            }),
            transcoding: Arc::new(move || transcoding.load(Ordering::Relaxed)),
            ..Services::default()
        },
    );
    let scope = Scope::Library(f.library);
    let request = |kind| tasks.request(kind, scope, Trigger::Added);
    request(Kind::Trickplay).await.unwrap();
    while tasks
        .running(Kind::Trickplay, scope)
        .unwrap()
        .progress
        .phase
        != "waiting for playback"
    {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    request(Kind::Thumbnails).await.unwrap();
    // A file that went missing after the task listed it is skipped.
    sqlx::query("UPDATE media_file SET status = 'missing' WHERE relative_path = 'gone.mp4'")
        .execute(&f.pool)
        .await
        .unwrap();
    busy.store(false, Ordering::Relaxed);

    tasks.wait_idle(Kind::Thumbnails, scope).await;
    let running = tasks
        .running(Kind::Trickplay, scope)
        .expect("trickplay carries on after the thumbnails");
    assert!(running.progress.done < 3);

    tasks.wait_idle(Kind::Trickplay, scope).await;
    let (state, outcome): (String, String) =
        sqlx::query_as("SELECT state, outcome FROM task WHERE kind = 'trickplay'")
            .fetch_one(&f.pool)
            .await
            .unwrap();
    assert_eq!(state, "ok");
    let outcome: serde_json::Value = serde_json::from_str(&outcome).unwrap();
    assert_eq!(outcome["made"], 3);
}
