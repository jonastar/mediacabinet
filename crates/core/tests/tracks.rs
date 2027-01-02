//! The audio and subtitles remembered for a library or a title, and what they
//! pick in a file.

use cabinet_core::playback::{self, Version};
use cabinet_core::subtitle_delay;
use cabinet_core::tracks::{self, Kind, Scope, Subtitles, Tracks};
use sqlx::SqlitePool;
use tempfile::TempDir;

const LIBRARY: Scope = Scope::Library(1);
const SHOW: Scope = Scope::Title(1);

/// An anime library (1) with a show (1) and a file (1): Japanese and English
/// audio, and English subtitles that are forced, pictures, and text.
async fn db() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO app_user (id, name, role) VALUES (1, 'jo', 'admin'), (2, 'kim', 'user');
         INSERT INTO library (id, name, kind) VALUES (1, 'Anime', 'tv');
         INSERT INTO item (id, kind, title, library_id) VALUES (1, 'series', 'Show', 1);
         INSERT INTO series (item_id) VALUES (1);
         INSERT INTO library_root (id, library_id, path, layout_top, layout_file) VALUES (1, 1, '/a', '{series}/{filename}', '');
         INSERT INTO media_file (id, root_id, library_id, relative_path, size, mtime) VALUES (1, 1, 1, 'Show/1.mkv', 1, 1);
         INSERT INTO media_stream (file_id, stream_index, kind, codec, language, is_default, is_forced) VALUES
             (1, 0, 'video', 'h264', NULL, 1, 0),
             (1, 1, 'audio', 'aac', 'eng', 0, 0),
             (1, 2, 'audio', 'aac', 'jpn', 1, 0),
             (1, 3, 'audio', 'aac', 'eng', 0, 0),
             (1, 4, 'subtitle', 'ass', 'eng', 0, 1),
             (1, 5, 'subtitle', 'hdmv_pgs_subtitle', 'eng', 0, 0),
             (1, 6, 'subtitle', 'ass', 'eng', 0, 0);",
    )
    .execute(&pool)
    .await
    .unwrap();
    (dir, pool)
}

async fn file(pool: &SqlitePool) -> Version {
    playback::version_of_file(pool, 1).await.unwrap().unwrap()
}

fn audio(language: &str) -> Tracks {
    Tracks {
        audio: Some(language.into()),
        subtitles: None,
    }
}

fn subtitles(kind: Kind, language: &str) -> Tracks {
    Tracks {
        audio: None,
        subtitles: Some(Subtitles::On {
            kind,
            language: Some(language.into()),
        }),
    }
}

#[tokio::test]
async fn picks_tracks_by_language() {
    let (_dir, pool) = db().await;
    let mut file = file(&pool).await;
    assert_eq!(Tracks::default().audio_in(&file), None);
    assert_eq!(audio("eng").audio_in(&file), Some(1));
    assert_eq!(audio("nor").audio_in(&file), None, "the file's default");
    file.audio[2].is_default = true;
    assert_eq!(audio("eng").audio_in(&file), Some(3));

    let shown = |t: Tracks, file: &Version| t.subtitle_in(file);
    assert_eq!(shown(Tracks::default(), &file), None);
    let full = || subtitles(Kind::Full, "eng");
    assert_eq!(shown(full(), &file).as_deref(), Some("stream:6"));
    assert_eq!(
        shown(subtitles(Kind::Forced, "eng"), &file).as_deref(),
        Some("stream:4")
    );
    assert_eq!(shown(subtitles(Kind::Full, "nor"), &file), None);
    // For the hard of hearing will do for full, and the other way round.
    file.subtitles[2].hearing_impaired = true;
    assert_eq!(shown(full(), &file).as_deref(), Some("stream:5"));
    file.subtitles.remove(1);
    assert_eq!(shown(full(), &file).as_deref(), Some("stream:6"));
    // Forced ones aren't the dialogue.
    file.subtitles.truncate(1);
    assert_eq!(shown(full(), &file), None);
}

#[tokio::test]
async fn a_title_wins_over_its_library() {
    let (_dir, pool) = db().await;
    let now = async || tracks::for_title(&pool, 1, 1, 1).await.unwrap();
    assert_eq!(now().await, (Tracks::default(), false));

    // One pick leaves the other as it was.
    tracks::save(&pool, 1, LIBRARY, audio("jpn")).await.unwrap();
    tracks::save(&pool, 1, LIBRARY, subtitles(Kind::Full, "eng"))
        .await
        .unwrap();
    let library = Tracks {
        audio: Some("jpn".into()),
        ..subtitles(Kind::Full, "eng")
    };
    assert_eq!(now().await, (library.clone(), false));

    tracks::save(&pool, 1, SHOW, audio("eng")).await.unwrap();
    let (show, own) = now().await;
    assert!(own);
    assert_eq!(show.audio.as_deref(), Some("eng"));
    assert_eq!(show.subtitles, library.subtitles, "from the library");

    let off = Tracks {
        audio: None,
        subtitles: Some(Subtitles::Off),
    };
    tracks::save(&pool, 1, SHOW, off).await.unwrap();
    assert_eq!(now().await.0.subtitles, Some(Subtitles::Off));

    tracks::replace(&pool, 1, SHOW, None).await.unwrap();
    assert_eq!(now().await, (library, false));
    // Someone else's are their own.
    assert_eq!(
        tracks::for_title(&pool, 2, 1, 1).await.unwrap(),
        (Tracks::default(), false)
    );
}

#[tokio::test]
async fn subtitle_delays_are_per_user_and_track() {
    let (_dir, pool) = db().await;
    sqlx::raw_sql(
        "INSERT INTO sidecar (id, file_id, root_id, relative_path, kind)
         VALUES (6, 1, 1, 'Show/1.srt', 'subtitle')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let of = async |user| subtitle_delay::of_file(&pool, user, 1).await.unwrap();
    let save = async |track: &str, ms| {
        subtitle_delay::save(&pool, 1, 1, track, ms).await.unwrap();
    };
    save("stream:6", 300).await;
    save("stream:6", -1500).await;
    // The same number, but another track.
    save("sidecar:6", 200).await;
    let both = [("stream:6".to_string(), -1500), ("sidecar:6".into(), 200)];
    assert_eq!(of(1).await, both.into());
    assert!(of(2).await.is_empty());
    save("stream:6", 0).await;
    assert_eq!(of(1).await, [("sidecar:6".to_string(), 200)].into());
    sqlx::query("DELETE FROM sidecar")
        .execute(&pool)
        .await
        .unwrap();
    assert!(of(1).await.is_empty());
}

/// An `.idx` is the index of a VobSub's pictures, and never becomes text.
#[tokio::test]
async fn subtitle_files_with_pictures_are_not_text() {
    let (_dir, pool) = db().await;
    sqlx::raw_sql(
        "INSERT INTO sidecar (file_id, root_id, relative_path, kind) VALUES
         (1, 1, 'Show/1.en.idx', 'subtitle'), (1, 1, 'Show/1.en.srt', 'subtitle'),
         (1, 1, 'Show/1.en.sub', 'subtitle'), (1, 1, 'Show/1.no.SUP', 'subtitle')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let version = cabinet_core::playback::version_of_file(&pool, 1)
        .await
        .unwrap()
        .unwrap();
    let text: Vec<(Option<&str>, bool)> = version
        .subtitles
        .iter()
        .filter(|t| t.external)
        .map(|t| (t.codec.as_deref(), t.text))
        .collect();
    assert_eq!(
        text,
        [
            (Some("idx"), false),
            (Some("srt"), true),
            (Some("sub"), false),
            (Some("sup"), false),
        ]
    );
}
