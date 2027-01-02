//! Movies, and searching the library.

use serde::Serialize;
use sqlx::{SqliteConnection, SqlitePool};
use utoipa::ToSchema;

use crate::acquisition::{self, Acquisition};

use super::rules::{Presence, ReleaseState, State};
use super::{
    CatalogError, ContinueItem, EpisodeNumber, EpisodeRef, ExternalId, FILE_ROWS, LinkedFile,
    SeriesSummary, WatchState,
};

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MovieSummary {
    pub id: i64,
    pub library_id: i64,
    pub title: String,
    pub year: Option<i64>,
    pub runtime_seconds: Option<i64>,
    /// ReleaseState date, Unix seconds.
    pub released_at: Option<i64>,
    pub presence: Presence,
    pub release: ReleaseState,
    pub monitored: bool,
    pub wanted: bool,
    /// Present files: versions and editions.
    pub versions: i64,
    /// When its first file arrived, Unix seconds; none without files.
    pub added_at: Option<i64>,
    pub watch: Option<WatchState>,
    pub genres: Vec<String>,
    /// Artwork kinds available from `/api/artwork/{id}/{kind}`: poster, backdrop,
    /// and `thumbnail`, a frame from the video.
    pub artwork: Vec<String>,
}

impl MovieSummary {
    /// For keep watching, when it's started, not finished and there to play.
    pub(super) fn to_continue(&self) -> Option<ContinueItem> {
        let watch = self.watch.as_ref()?;
        if watch.played || watch.position_seconds <= 0.0 || self.presence != Presence::Present {
            return None;
        }
        Some(ContinueItem {
            library_id: self.library_id,
            item_id: self.id,
            title: self.title.clone(),
            series_id: None,
            episode: None,
            view_name: None,
            year: self.year,
            runtime_seconds: self.runtime_seconds,
            artwork: self.artwork.clone(),
            position_seconds: watch.position_seconds,
            last_played_at: watch.last_played_at?,
        })
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MovieDetail {
    #[serde(flatten)]
    pub summary: MovieSummary,
    pub original_title: Option<String>,
    pub overview: Option<String>,
    pub primary_provider: Option<String>,
    pub external_ids: Vec<ExternalId>,
    pub files: Vec<LinkedFile>,
    pub locked_fields: Vec<String>,
    pub refreshed_at: Option<i64>,
    pub refresh_error: Option<String>,
    /// What external tools report about getting it, newest first.
    pub acquisitions: Vec<Acquisition>,
    /// Someone reported a problem with it, and it isn't resolved yet.
    pub problem: Option<crate::flags::Problem>,
}

#[derive(sqlx::FromRow)]
struct MovieExtra {
    original_title: Option<String>,
    overview: Option<String>,
    primary_provider: Option<String>,
    metadata_locked: String,
    refreshed_at: Option<i64>,
    refresh_error: Option<String>,
}

#[derive(sqlx::FromRow)]
struct EpisodeHitRow {
    library_id: i64,
    series_id: i64,
    series_title: String,
    id: i64,
    title: String,
    airs_at: Option<i64>,
    airs_tz: Option<String>,
    runtime_seconds: Option<i64>,
    season: Option<i64>,
    number: Option<i64>,
    has_still: bool,
}

#[derive(sqlx::FromRow)]
pub(super) struct MovieRow {
    id: i64,
    library_id: i64,
    title: String,
    year: Option<i64>,
    runtime_seconds: Option<i64>,
    airs_at: Option<i64>,
    present: i64,
    added_at: Option<i64>,
    presence: String,
    release: String,
    monitored: bool,
    wanted_reason: Option<String>,
    position_seconds: Option<f64>,
    played: Option<bool>,
    last_played_at: Option<i64>,
}

pub(super) const MOVIE_SELECT: &str =
    "SELECT i.id, i.library_id, i.title, i.year, i.runtime_seconds, i.airs_at,
        (SELECT count(*) FROM file_link l JOIN media_file f ON f.id = l.file_id
         WHERE l.item_id = i.id AND f.status = 'present') AS present,
        (SELECT min(f.first_seen) FROM file_link l JOIN media_file f ON f.id = l.file_id
         WHERE l.item_id = i.id) AS added_at,
        st.presence, st.release, st.monitored,
        (SELECT w.reason FROM item_wanted w WHERE w.item_id = i.id) AS wanted_reason,
        s.position_seconds, s.played, s.last_played_at
     FROM item i
     JOIN item_state st ON st.item_id = i.id
     LEFT JOIN user_item_state s ON s.item_id = i.id AND s.user_id = ?1
     WHERE i.kind = 'movie'";

pub(super) async fn summary(
    conn: &mut SqliteConnection,
    row: MovieRow,
) -> Result<MovieSummary, sqlx::Error> {
    let (genres, artwork) = super::genres_and_artwork(conn, row.id).await?;
    let state = State::parse(&row.presence, &row.release);
    let monitored = row.monitored;
    Ok(MovieSummary {
        id: row.id,
        library_id: row.library_id,
        title: row.title,
        year: row.year,
        runtime_seconds: row.runtime_seconds,
        released_at: row.airs_at,
        presence: state.presence,
        release: state.release,
        monitored,
        wanted: row.wanted_reason.is_some(),
        versions: row.present,
        added_at: row.added_at.filter(|_| state.presence != Presence::Absent),
        watch: row.position_seconds.map(|position_seconds| WatchState {
            position_seconds,
            played: row.played.unwrap_or(false),
            last_played_at: row.last_played_at,
        }),
        genres,
        artwork,
    })
}

/// Movies by title: those in `library`, or all of them. A folder library's videos
/// aren't movies to anyone browsing, so only asking for that library lists them.
pub async fn list_movies(
    pool: &SqlitePool,
    user: Option<i64>,
    library: Option<i64>,
) -> Result<Vec<MovieSummary>, CatalogError> {
    let mut conn = pool.acquire().await?;
    let rows: Vec<MovieRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{MOVIE_SELECT}
           AND (i.library_id = ?2
                OR (?2 IS NULL AND i.library_id IN (SELECT id FROM library WHERE kind = 'movies')))
         ORDER BY coalesce(i.sort_title, i.title) COLLATE NOCASE, i.id"
    )))
    .bind(user)
    .bind(library)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(summary(&mut conn, row).await?);
    }
    Ok(out)
}

pub async fn movie_detail(
    pool: &SqlitePool,
    id: i64,
    user: Option<i64>,
) -> Result<MovieDetail, CatalogError> {
    let mut conn = pool.acquire().await?;
    let row: MovieRow =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{MOVIE_SELECT} AND i.id = ?2")))
            .bind(user)
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?
            .ok_or(CatalogError::NotFound)?;
    let summary = summary(&mut conn, row).await?;
    let extra: MovieExtra = sqlx::query_as(
        "SELECT original_title, overview, primary_provider, metadata_locked, refreshed_at, refresh_error
         FROM item WHERE id = ?",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    let external_ids = super::external_ids(&mut *conn, id).await?;
    let files: Vec<super::FileRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{FILE_ROWS}
         WHERE l.item_id = ? AND f.status <> 'removed'
         ORDER BY f.status = 'present' DESC, l.preferred DESC, l.edition IS NOT NULL, v.height DESC,
                  l.part, f.id"
    )))
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let acquisitions = acquisition::for_item(&mut *conn, id, super::now()).await?;
    let problem = crate::flags::for_item(&mut conn, id, user).await?;
    Ok(MovieDetail {
        summary,
        original_title: extra.original_title,
        overview: extra.overview,
        primary_provider: extra.primary_provider,
        external_ids,
        files: files.into_iter().map(Into::into).collect(),
        locked_fields: serde_json::from_str(&extra.metadata_locked).unwrap_or_default(),
        refreshed_at: extra.refreshed_at,
        refresh_error: extra.refresh_error,
        acquisitions,
        problem,
    })
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EpisodeHit {
    pub library_id: i64,
    pub series_id: i64,
    pub series_title: String,
    #[serde(flatten)]
    pub episode: EpisodeRef,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SearchResults {
    pub series: Vec<SeriesSummary>,
    pub movies: Vec<MovieSummary>,
    pub episodes: Vec<EpisodeHit>,
}

/// Library search by title, ignoring case. Series and movies first, then episodes.
pub async fn search(
    pool: &SqlitePool,
    query: &str,
    user: Option<i64>,
    now: i64,
) -> Result<SearchResults, CatalogError> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(SearchResults {
            series: Vec::new(),
            movies: Vec::new(),
            episodes: Vec::new(),
        });
    }
    let pattern = format!(
        "%{}%",
        q.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let series_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM item WHERE kind = 'series'
           AND (title LIKE ?1 ESCAPE '\\' OR original_title LIKE ?1 ESCAPE '\\')
         ORDER BY title COLLATE NOCASE LIMIT 20",
    )
    .bind(&pattern)
    .fetch_all(pool)
    .await?;
    let mut conn = pool.acquire().await?;
    let mut series = Vec::new();
    for id in series_ids {
        if let Ok(summary) = super::series_summary(&mut conn, id, user, now).await {
            series.push(summary);
        }
    }

    let rows: Vec<MovieRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{MOVIE_SELECT} AND (i.title LIKE ?2 ESCAPE '\\' OR i.original_title LIKE ?2 ESCAPE '\\')
         ORDER BY i.title COLLATE NOCASE LIMIT 20"
    )))
    .bind(user)
    .bind(&pattern)
    .fetch_all(&mut *conn)
    .await?;
    let mut movies = Vec::new();
    for row in rows {
        movies.push(summary(&mut conn, row).await?);
    }

    let hits: Vec<EpisodeHitRow> = sqlx::query_as(
            "SELECT s.library_id, s.id AS series_id, s.title AS series_title, e.id, e.title, e.airs_at, e.airs_tz,
                    e.runtime_seconds, os.number AS season, oe.episode_number AS number,
                    (EXISTS (SELECT 1 FROM item_artwork a WHERE a.item_id = e.id AND a.kind = 'still')
                     OR EXISTS (SELECT 1 FROM file_link l
                                JOIN file_thumbnail t ON t.file_id = l.file_id
                                WHERE l.item_id = e.id AND t.error IS NULL))
                        AS has_still
             FROM item e JOIN item s ON s.id = e.parent_id
             LEFT JOIN ordering o ON o.series_id = s.id AND o.is_default
             LEFT JOIN ordering_entry oe ON oe.ordering_id = o.id AND oe.item_id = e.id
             LEFT JOIN ordering_season os ON os.id = oe.ordering_season_id
             WHERE e.kind = 'episode' AND e.title LIKE ?1 ESCAPE '\\' AND e.title NOT LIKE 'Episode %'
             GROUP BY e.id ORDER BY s.title COLLATE NOCASE, oe.position LIMIT 20",
        )
        .bind(&pattern)
        .fetch_all(&mut *conn)
        .await?;
    let episodes = hits
        .into_iter()
        .map(
            |EpisodeHitRow {
                 library_id,
                 series_id,
                 series_title,
                 id,
                 title,
                 airs_at,
                 airs_tz,
                 runtime_seconds: runtime,
                 season,
                 number,
                 has_still,
             }| {
                EpisodeHit {
                    library_id,
                    series_id,
                    series_title,
                    episode: EpisodeRef {
                        item_id: id,
                        title,
                        number: EpisodeNumber::from_parts(season, number),
                        airs_at,
                        airs_time_known: airs_tz.is_some(),
                        runtime_seconds: runtime,
                        artwork: super::episode_artwork(has_still),
                    },
                }
            },
        )
        .collect();
    Ok(SearchResults {
        series,
        movies,
        episodes,
    })
}
