//! Which audio and subtitles a user gets: what they last picked in the library,
//! or for the title. Design: `docs/playback-preferences.md`.

use sqlx::SqlitePool;

use crate::playback::{SubtitleTrack, Version};

/// What a pick is remembered for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Library(i64),
    /// A movie, or a series for its episodes.
    Title(i64),
}

impl Scope {
    fn ids(self) -> (Option<i64>, Option<i64>) {
        match self {
            Scope::Library(id) => (Some(id), None),
            Scope::Title(id) => (None, Some(id)),
        }
    }
}

/// The audio and subtitles picked; none where nothing was.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tracks {
    /// ISO 639-2/B.
    pub audio: Option<String>,
    pub subtitles: Option<Subtitles>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subtitles {
    Off,
    On {
        kind: Kind,
        language: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Full,
    Forced,
    HearingImpaired,
}

impl Kind {
    fn of(track: &SubtitleTrack) -> Kind {
        if track.forced {
            Kind::Forced
        } else if track.hearing_impaired {
            Kind::HearingImpaired
        } else {
            Kind::Full
        }
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Full => "full",
            Kind::Forced => "forced",
            Kind::HearingImpaired => "hearing_impaired",
        }
    }
}

impl Subtitles {
    pub fn of(track: &SubtitleTrack) -> Subtitles {
        Subtitles::On {
            kind: Kind::of(track),
            language: track.language.clone(),
        }
    }
}

impl Tracks {
    /// The audio stream to play: one in the language, the file's default if it
    /// is. None for the file's own choice, also when it hasn't got the language.
    pub fn audio_in(&self, version: &Version) -> Option<i64> {
        let wanted = self.audio.as_deref()?;
        let matching = || {
            version
                .audio
                .iter()
                .filter(|t| t.language.as_deref() == Some(wanted))
        };
        matching()
            .find(|t| t.is_default)
            .or_else(|| matching().next())
            .map(|t| t.index)
    }

    /// The subtitles to show, if any. Full ones and those for the hard of
    /// hearing stand in for each other; forced ones, which only cover signs and
    /// foreign speech, don't. Text comes before pictures, which have to be
    /// drawn onto the video.
    pub fn subtitle_in(&self, version: &Version) -> Option<String> {
        let Some(Subtitles::On { kind, language }) = &self.subtitles else {
            return None;
        };
        version
            .subtitles
            .iter()
            .filter(|t| t.language == *language)
            .filter(|t| (Kind::of(t) == Kind::Forced) == (*kind == Kind::Forced))
            .min_by_key(|t| (Kind::of(t) != *kind, !t.text))
            .map(|t| t.id.clone())
    }

    /// These, and `other`'s where nothing was picked.
    fn or(self, other: Tracks) -> Tracks {
        Tracks {
            audio: self.audio.or(other.audio),
            subtitles: self.subtitles.or(other.subtitles),
        }
    }
}

/// What's remembered for `scope`; none when nothing is.
pub async fn get(
    pool: &SqlitePool,
    user: i64,
    scope: Scope,
) -> Result<Option<Tracks>, sqlx::Error> {
    let (library, item) = scope.ids();
    let row: Option<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT audio_language, subtitle_kind, subtitle_language FROM track_setting
         WHERE user_id = ? AND library_id IS ? AND item_id IS ?",
    )
    .bind(user)
    .bind(library)
    .bind(item)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(audio, kind, language)| {
        let on = |kind| Subtitles::On { kind, language };
        Tracks {
            audio,
            subtitles: match kind.as_deref() {
                Some("off") => Some(Subtitles::Off),
                Some("full") => Some(on(Kind::Full)),
                Some("forced") => Some(on(Kind::Forced)),
                Some("hearing_impaired") => Some(on(Kind::HearingImpaired)),
                _ => None,
            },
        }
    }))
}

/// What to play of a title, and whether it has settings of its own.
pub async fn for_title(
    pool: &SqlitePool,
    user: i64,
    library: i64,
    title: i64,
) -> Result<(Tracks, bool), sqlx::Error> {
    let own = get(pool, user, Scope::Title(title)).await?;
    let library = get(pool, user, Scope::Library(library)).await?;
    let has_own = own.is_some();
    Ok((
        own.unwrap_or_default().or(library.unwrap_or_default()),
        has_own,
    ))
}

/// Remembers what was picked for `scope`, and leaves the rest as it was.
pub async fn save(
    pool: &SqlitePool,
    user: i64,
    scope: Scope,
    picked: Tracks,
) -> Result<(), sqlx::Error> {
    let before = get(pool, user, scope).await?.unwrap_or_default();
    replace(pool, user, scope, Some(picked.or(before))).await
}

/// Puts `tracks` in place of what's remembered for `scope`; none forgets it.
pub async fn replace(
    pool: &SqlitePool,
    user: i64,
    scope: Scope,
    tracks: Option<Tracks>,
) -> Result<(), sqlx::Error> {
    let (library, item) = scope.ids();
    let mut tx = crate::db::begin_write(pool).await?;
    sqlx::query("DELETE FROM track_setting WHERE user_id = ? AND library_id IS ? AND item_id IS ?")
        .bind(user)
        .bind(library)
        .bind(item)
        .execute(&mut *tx)
        .await?;
    if let Some(tracks) = tracks {
        let (kind, language) = match tracks.subtitles {
            None => (None, None),
            Some(Subtitles::Off) => (Some("off"), None),
            Some(Subtitles::On { kind, language }) => (Some(kind.name()), language),
        };
        sqlx::query(
            "INSERT INTO track_setting
                 (user_id, library_id, item_id, audio_language, subtitle_kind, subtitle_language)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(user)
        .bind(library)
        .bind(item)
        .bind(tracks.audio)
        .bind(kind)
        .bind(language)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}
