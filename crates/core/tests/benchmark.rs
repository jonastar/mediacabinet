//! The transcoding benchmark: what it measures, where it keeps it, and when the
//! speeds are stale.

use std::fs;
use std::path::Path;

use cabinet_core::benchmark::{self, Benchmarker};
use cabinet_core::library::{self, NewRoot};
use cabinet_core::playback::{Accel, HwAccel};
use cabinet_core::scan::ScanService;
use cabinet_core::tasks::{Kind, Scope, Services, Tasks, Trigger};

fn has_ffmpeg() -> bool {
    let ok = |program: &str| {
        std::process::Command::new(program)
            .arg("-version")
            .output()
            .is_ok_and(|o| o.status.success())
    };
    ok("ffmpeg") && ok("ffprobe")
}

/// A 1080p clip long enough to be measured, with sound.
fn make_clip(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let status = std::process::Command::new("ffmpeg")
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"])
        .args([
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=1920x1080:rate=10:duration=70",
        ])
        .args(["-f", "lavfi", "-i", "sine=duration=70"])
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
        ])
        .args(["-c:a", "aac", "-shortest"])
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success());
}

#[tokio::test]
async fn measures_each_preset_on_a_file_of_each_kind() {
    if !has_ffmpeg() {
        eprintln!("skipping: ffmpeg not installed");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    let media = dir.path().join("media");
    make_clip(&media.join("clip.mp4"));
    let library = library::create(&pool, "Clips", "folders").await.unwrap().id;
    let root = library::add_root(
        &pool,
        library,
        NewRoot {
            path: media.to_str().unwrap(),
            write_policy: "read_only",
            read_only: None,
            layout_template: "{video}",
            is_import_target: false,
        },
    )
    .await
    .unwrap()
    .id;
    let scans = ScanService::new(Tasks::new(pool.clone(), Services::default()));
    scans.request(root, Trigger::Manual).await.unwrap();
    scans.wait_idle(root).await;

    let software = Accel::from(HwAccel::Software);
    let print = benchmark::fingerprint(Path::new("ffmpeg"), &software).await;
    assert!(print.starts_with("ffmpeg version"), "{print}");
    assert!(print.ends_with("· libx264 · zscale"), "{print}");
    assert_eq!(
        benchmark::unmeasured(&pool, &print).await.unwrap(),
        ["1080p"]
    );

    let tasks = Tasks::new(
        pool.clone(),
        Services {
            benchmarker: Some(Benchmarker {
                ffmpeg: "ffmpeg".into(),
                // A GPU that isn't there, so measuring falls back as playback does.
                current: {
                    let print = print.clone();
                    let ladder = vec![
                        Accel::from(HwAccel::Vaapi {
                            device: "/dev/dri/no-such-device".into(),
                        }),
                        software.clone(),
                    ];
                    std::sync::Arc::new(move || (ladder.clone(), print.clone()))
                },
                dir: dir.path().join("bench"),
            }),
            ..Services::default()
        },
    );
    tasks
        .request(Kind::TranscodeBenchmark, Scope::Server, Trigger::Manual)
        .await
        .unwrap();
    tasks
        .wait_idle(Kind::TranscodeBenchmark, Scope::Server)
        .await;
    let (state, error): (String, Option<String>) = sqlx::query_as(
        "SELECT state, error FROM task WHERE kind = 'transcode_benchmark'
           AND library_id IS NULL AND root_id IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((state.as_str(), error), ("ok", None));

    // Its own size, and each it can be converted down to; the lower 1080p rung
    // isn't smaller than this small file.
    let measured = benchmark::measurements(&pool, &print).await.unwrap();
    let presets: Vec<_> = measured.iter().map(|m| m.preset.as_str()).collect();
    assert_eq!(presets, ["1080p_high", "720p", "480p"]);
    assert!(measured.iter().all(|m| m.class == "1080p" && m.current));
    assert!(measured.iter().all(|m| m.speed > 0.0), "{measured:?}");
    assert_eq!(measured[0].file_name.as_deref(), Some("clip.mp4"));
    assert!(!dir.path().join("bench").exists(), "scratch space removed");

    assert!(
        benchmark::unmeasured(&pool, &print)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(benchmark::load(&pool, &print).await.unwrap().knows("1080p"));
    // Another ffmpeg or encoder makes them stale.
    assert_eq!(
        benchmark::unmeasured(&pool, "ffmpeg version 8 · h264_nvenc · zscale")
            .await
            .unwrap(),
        ["1080p"]
    );
    let stale = benchmark::measurements(&pool, "another").await.unwrap();
    assert!(stale.iter().all(|m| !m.current));
}
