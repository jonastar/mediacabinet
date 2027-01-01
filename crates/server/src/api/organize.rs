//! Writing to the library: imports, organising by template, moving series.

use std::path::PathBuf;

use axum::Json;
use axum::extract::{Path, State};
use cabinet_core::import_plan::{self, Choice, ImportGroup, TitleCandidate};
use cabinet_core::imports::{self, ImportGuess, ImportListing, ImportsError};
use cabinet_core::layout::LibraryKind;
use cabinet_core::matcher::{add_title, episodes, identify_title, load_index};
use cabinet_core::organize::{
    self, FolderRename, ImportOptions, ImportResult, MovePlan, Naming, OrganizeApplied,
    OrganizeError, OrganizePreview, OrganizeScope, PlannedMove, SubtitleChoice, TransferMode,
};
use cabinet_core::parse::parse;
use cabinet_core::refs::{self, ItemRef, Position};
use cabinet_core::tasks::Trigger;
use serde::Deserialize;
use utoipa::ToSchema;

use super::ApiError;
use super::auth::Importer;
use super::error::ErrorBody;
use crate::AppState;

impl From<OrganizeError> for ApiError {
    fn from(err: OrganizeError) -> Self {
        match err {
            OrganizeError::NotFound => ApiError::NotFound,
            OrganizeError::Invalid(m) => ApiError::BadRequest(m),
            OrganizeError::Conflict(m) => ApiError::Conflict(m),
            OrganizeError::File(e) => ApiError::File(e),
            OrganizeError::Io(e) => ApiError::Internal(e.to_string()),
            OrganizeError::Db(e) => ApiError::Internal(e.to_string()),
        }
    }
}

impl From<ImportsError> for ApiError {
    fn from(err: ImportsError) -> Self {
        match err {
            ImportsError::NotFound => ApiError::NotFound,
            ImportsError::Invalid(m) => ApiError::BadRequest(m),
            ImportsError::Db(e) => ApiError::Internal(e.to_string()),
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ListImports {
    library_id: i64,
    /// Absolute path of a folder on the server, outside every library folder.
    path: String,
}

/// The videos in a folder that could be imported into a library, each with a
/// guess at which series episode or movie of the library it is, and whether it
/// looks finished downloading; and the same files grouped by series or movie,
/// with where each group goes and what needs a look. A title that isn't in the
/// library is looked up at the metadata provider, once per title; nothing is
/// added to the library.
#[utoipa::path(
    post,
    path = "/imports/list",
    tag = "libraries",
    request_body = ListImports,
    responses((status = 200, body = ImportListing), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn list_imports(
    State(state): State<AppState>,
    Json(body): Json<ListImports>,
) -> Result<Json<ImportListing>, ApiError> {
    let mut listing =
        imports::list(&state.db, body.library_id, &body.path, state.import_settle).await?;
    listing.groups = import_plan::plan(
        &state.db,
        &state.provider,
        state.match_settings.accept,
        body.library_id,
        &listing,
    )
    .await?;
    Ok(Json(listing))
}

#[derive(Deserialize, ToSchema)]
pub struct ImportFile {
    /// Absolute path of the video on the server.
    path: String,
    /// The episodes of one series, or a movie.
    items: Vec<i64>,
    /// `copy`, `hardlink` or `move`.
    mode: TransferMode,
    /// `layout` (default) renames by the folder's layout; `keep` keeps the name.
    #[serde(default = "layout")]
    naming: Naming,
    /// Remove the items' existing files. Off by default: they're kept as other
    /// versions, and the new one plays first.
    #[serde(default)]
    replace: bool,
    #[serde(default)]
    dry_run: bool,
    /// The subtitles to bring, each named for the video by its language. Left
    /// out, those named after the video come as they are.
    #[serde(default)]
    subtitles: Option<Vec<SubtitleChoice>>,
    /// For a movie split over files: which part it is, 0 for none. Left out,
    /// it's read from the name (`CD1`, `part2`).
    #[serde(default)]
    part: Option<i64>,
}

fn layout() -> Naming {
    Naming::Layout
}

/// Runs work that changes files on disk and then the database to its end, also
/// when the client leaves and its request is dropped.
pub(super) async fn to_the_end<T: Send + 'static>(
    work: impl Future<Output = T> + Send + 'static,
) -> T {
    match tokio::spawn(work).await {
        Ok(done) => done,
        // Never aborted, so it panicked: go on as if it had run here.
        Err(e) => std::panic::resume_unwind(e.into_panic()),
    }
}

/// Imports one file by hand, as the import tool does: into the series' folder,
/// or the library's folder for new items, with its sidecars.
#[utoipa::path(
    post,
    path = "/imports/file",
    tag = "libraries",
    request_body = ImportFile,
    responses(
        (status = 200, body = ImportResult),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody)
    )
)]
pub async fn import_file(
    State(state): State<AppState>,
    Json(body): Json<ImportFile>,
) -> Result<Json<ImportResult>, ApiError> {
    let source = PathBuf::from(&body.path);
    let roots: Vec<String> = sqlx::query_scalar("SELECT path FROM library_root")
        .fetch_all(&state.db)
        .await?;
    if roots.iter().any(|r| source.starts_with(r)) {
        return Err(ApiError::BadRequest(
            "That file is already in a library folder. Use Organise to move it.".into(),
        ));
    }
    to_the_end(async move {
        let result = organize::import_file(
            &state.db,
            &state.prober,
            &source,
            &body.items,
            ImportOptions {
                mode: body.mode,
                naming: Some(body.naming),
                replace: body.replace,
                prefer: true,
                dry_run: body.dry_run,
                subtitles: body.subtitles,
                part: body.part,
            },
        )
        .await?;
        if !body.dry_run {
            cabinet_core::index::request_due(&state.tasks, None, Trigger::Added).await;
        }
        Ok(Json(result))
    })
    .await
}

#[derive(Deserialize, ToSchema)]
pub struct ImportRequest {
    /// Absolute path of the file on the server.
    path: String,
    /// The episode, movie or series: `item:<id>` or `<provider>:<id>`.
    item: String,
    /// Episodes of that series, e.g. `["S01E02", "S01E03"]` for a double episode.
    /// Without them, a series' episodes are read from the file name.
    #[serde(default)]
    episodes: Vec<String>,
    /// Ordering the episode numbers are in; default the series' default.
    ordering: Option<String>,
    /// `hardlink` (default), `copy` or `move`.
    #[serde(default)]
    mode: TransferMode,
    /// `layout` (default) renames the file by the root's layout; `keep` keeps its name.
    naming: Option<Naming>,
    /// Remove the items' existing files. Off by default: they're kept as other
    /// versions, and the new one plays first.
    #[serde(default)]
    replace: bool,
    /// Report where it would go without touching anything.
    #[serde(default)]
    dry_run: bool,
}

/// Hands a file over: places it by the naming asked for and the destination
/// root's layout, transfers it with its sidecars, and links it. Requires an API key or a
/// plugin's token.
#[utoipa::path(
    post,
    path = "/imports",
    tag = "integration",
    request_body = ImportRequest,
    responses(
        (status = 200, body = ImportResult),
        (status = 400, body = ErrorBody),
        (status = 401, body = ErrorBody),
        (status = 409, body = ErrorBody)
    )
)]
pub async fn import(
    _: Importer,
    State(state): State<AppState>,
    Json(body): Json<ImportRequest>,
) -> Result<Json<ImportResult>, ApiError> {
    let reference = ItemRef::parse(&body.item)?;
    let ordering = body.ordering.as_deref().unwrap_or("default");
    let top = refs::resolve(&state.db, &reference, None).await?;
    let items = if !body.episodes.is_empty() {
        let mut items = Vec::new();
        for e in &body.episodes {
            items.push(
                refs::resolve(&state.db, &reference, Some(&Position::parse(ordering, e)?)).await?,
            );
        }
        items
    } else {
        let kind: String = sqlx::query_scalar("SELECT kind FROM item WHERE id = ?")
            .bind(top)
            .fetch_one(&state.db)
            .await?;
        if kind == "series" {
            let name = std::path::Path::new(&body.path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            let index = load_index(&state.db, top).await?;
            episodes::resolve(&index, &parse(name), None, None)
                .map(|r| r.items)
                .ok_or_else(|| {
                    ApiError::BadRequest(format!(
                        "{name} doesn't name an episode of this series; pass episodes."
                    ))
                })?
        } else {
            vec![top]
        }
    };
    to_the_end(async move {
        let result = organize::import_file(
            &state.db,
            &state.prober,
            &PathBuf::from(&body.path),
            &items,
            ImportOptions {
                mode: body.mode,
                naming: body.naming,
                replace: body.replace,
                prefer: true,
                dry_run: body.dry_run,
                ..Default::default()
            },
        )
        .await?;
        if !body.dry_run {
            cabinet_core::index::request_due(&state.tasks, None, Trigger::Added).await;
        }
        Ok(Json(result))
    })
    .await
}

#[derive(Deserialize, ToSchema)]
pub struct DryRun {
    #[serde(default)]
    dry_run: bool,
}

/// Renames a series' or movie's files on writable roots, and a series' folder, to
/// match the layout.
#[utoipa::path(
    post,
    path = "/items/{id}/organize",
    tag = "items",
    params(("id" = i64, Path)),
    request_body = DryRun,
    responses((status = 200, body = MovePlan), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn organize_item(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<DryRun>,
) -> Result<Json<MovePlan>, ApiError> {
    let done = to_the_end(async move { organize::organize(&state.db, id, body.dry_run).await });
    Ok(Json(done.await?))
}

#[derive(Deserialize, ToSchema)]
pub struct PreviewOrganize {
    /// Every writable folder of this library.
    library_id: Option<i64>,
    /// One writable folder.
    root_id: Option<i64>,
    /// One series or movie.
    item_id: Option<i64>,
}

/// What renaming files to their folder's layout would change, for a library, a
/// folder, or a series or movie. Changes nothing; apply what you want to keep
/// with `/organize/apply`.
#[utoipa::path(
    post,
    path = "/organize/preview",
    tag = "libraries",
    request_body = PreviewOrganize,
    responses((status = 200, body = OrganizePreview), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn preview_organize(
    State(state): State<AppState>,
    Json(body): Json<PreviewOrganize>,
) -> Result<Json<OrganizePreview>, ApiError> {
    let scope = match (body.library_id, body.root_id, body.item_id) {
        (Some(id), None, None) => OrganizeScope::Library(id),
        (None, Some(id), None) => OrganizeScope::Root(id),
        (None, None, Some(id)) => OrganizeScope::Item(id),
        _ => {
            return Err(ApiError::BadRequest(
                "Give one of library_id, root_id or item_id.".into(),
            ));
        }
    };
    Ok(Json(organize::preview_organize(&state.db, scope).await?))
}

#[derive(Deserialize, ToSchema)]
pub struct ApplyOrganize {
    /// Moves from a preview, as they were given.
    #[serde(default)]
    moves: Vec<PlannedMove>,
    /// Series folders from a preview, renamed after the moves.
    #[serde(default)]
    folders: Vec<FolderRename>,
}

/// Applies moves from an Organise preview. Each is checked against its file as it
/// is now, so a stale preview fails per file instead of moving the wrong thing.
#[utoipa::path(
    post,
    path = "/organize/apply",
    tag = "libraries",
    request_body = ApplyOrganize,
    responses((status = 200, body = OrganizeApplied), (status = 400, body = ErrorBody))
)]
pub async fn apply_organize(
    State(state): State<AppState>,
    Json(body): Json<ApplyOrganize>,
) -> Result<Json<OrganizeApplied>, ApiError> {
    if body.moves.len() + body.folders.len() > 500 {
        return Err(ApiError::BadRequest(
            "Apply at most 500 moves at a time.".into(),
        ));
    }
    let done =
        to_the_end(
            async move { organize::apply_organize(&state.db, &body.moves, &body.folders).await },
        );
    Ok(Json(done.await?))
}

#[derive(Deserialize, ToSchema)]
pub struct MoveSeries {
    root_id: i64,
    #[serde(default)]
    dry_run: bool,
}

/// Moves a series' files to another root; the new folder becomes primary.
#[utoipa::path(
    post,
    path = "/series/{id}/move",
    tag = "items",
    params(("id" = i64, Path)),
    request_body = MoveSeries,
    responses((status = 200, body = MovePlan), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn move_series(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<MoveSeries>,
) -> Result<Json<MovePlan>, ApiError> {
    let done = to_the_end(async move {
        organize::move_series(&state.db, id, body.root_id, body.dry_run).await
    });
    Ok(Json(done.await?))
}

#[derive(Deserialize, ToSchema)]
pub struct FixFolderIds {
    root_id: i64,
    /// Ignored: read-only roots are never renamed. Kept so older clients still parse.
    #[serde(default)]
    #[allow(dead_code)]
    force: bool,
}

/// Renames a series' folder on a root so the provider IDs in its name, such as
/// `[tmdb-1399]`, are the series' own. Refused on read-only roots.
#[utoipa::path(
    post,
    path = "/series/{id}/fix-folder-ids",
    tag = "items",
    params(("id" = i64, Path)),
    request_body = FixFolderIds,
    responses(
        (status = 200, body = FolderRename),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody)
    )
)]
pub async fn fix_folder_ids(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<FixFolderIds>,
) -> Result<Json<FolderRename>, ApiError> {
    let done =
        to_the_end(async move { organize::fix_folder_ids(&state.db, id, body.root_id).await });
    Ok(Json(done.await?))
}

#[derive(Deserialize, ToSchema)]
pub struct IdentifyImport {
    library_id: i64,
    /// The video's path below the folder looked at: its name, and its folder's
    /// if it has one, are what it's searched by.
    relative_path: String,
}

/// Searches the metadata provider for a file to import that nothing in the
/// library matched, by its name and its folder's: the closest results, best first.
#[utoipa::path(
    post,
    path = "/imports/identify",
    tag = "libraries",
    request_body = IdentifyImport,
    responses(
        (status = 200, body = Vec<TitleCandidate>),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn identify_import(
    State(state): State<AppState>,
    Json(body): Json<IdentifyImport>,
) -> Result<Json<Vec<TitleCandidate>>, ApiError> {
    let kind = import_kind(&state, body.library_id).await?;
    let hints = imports::hints(&body.relative_path);
    let found = identify_title(&state.provider, kind, &hints).await?;
    Ok(Json(
        found
            .into_iter()
            .take(5)
            .map(|c| TitleCandidate::new(&state.provider, kind, c))
            .collect(),
    ))
}

#[derive(Deserialize, ToSchema)]
pub struct PlanImportAs {
    library_id: i64,
    /// A series or movie in the library…
    item_id: Option<i64>,
    /// …or one at the metadata provider (the library's, if it's there).
    provider_id: Option<String>,
    /// The videos' paths below the folder looked at.
    relative_paths: Vec<String>,
}

/// Files to import as a series or movie someone chose, for the import sheet's
/// Change show and Move to show: their episodes read from the names, where they
/// go and what needs a look. Rows point into `relative_paths`. Nothing is added.
#[utoipa::path(
    post,
    path = "/imports/plan",
    tag = "libraries",
    request_body = PlanImportAs,
    responses(
        (status = 200, body = ImportGroup),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody)
    )
)]
pub async fn plan_import_as(
    State(state): State<AppState>,
    Json(body): Json<PlanImportAs>,
) -> Result<Json<ImportGroup>, ApiError> {
    import_kind(&state, body.library_id).await?;
    let choice = match (body.item_id, body.provider_id) {
        (Some(item), _) => Choice::Item(item),
        (None, Some(id)) => Choice::Provider(id),
        (None, None) => {
            return Err(ApiError::BadRequest(
                "Say which series or movie: item_id or provider_id.".into(),
            ));
        }
    };
    Ok(Json(
        import_plan::plan_as(
            &state.db,
            &state.provider,
            body.library_id,
            choice,
            &body.relative_paths,
        )
        .await?,
    ))
}

/// A movie or TV library's kind; folder libraries don't import.
async fn import_kind(state: &AppState, library: i64) -> Result<LibraryKind, ApiError> {
    let kind: String = sqlx::query_scalar("SELECT kind FROM library WHERE id = ?")
        .bind(library)
        .fetch_optional(&state.db)
        .await?
        .ok_or(ApiError::NotFound)?;
    match LibraryKind::parse(&kind) {
        Some(LibraryKind::Folders) | None => Err(ApiError::BadRequest(
            "A folder library doesn't import: add the folder to it instead.".into(),
        )),
        Some(kind) => Ok(kind),
    }
}

#[derive(Deserialize, ToSchema)]
pub struct AddForImport {
    library_id: i64,
    /// The series' or movie's ID at the metadata provider, to add it.
    provider_id: Option<String>,
    /// Or a series or movie already in the library.
    item_id: Option<i64>,
    /// The video's path below the folder looked at, to read its episodes from.
    relative_path: String,
}

/// Says what a file to import is, once its series or movie is known: for a
/// series, the episodes its name says, if it says. A series or movie from the
/// metadata provider is added to the library first (or found, if it's there).
#[utoipa::path(
    post,
    path = "/imports/add",
    tag = "libraries",
    request_body = AddForImport,
    responses(
        (status = 200, body = ImportGuess),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn add_for_import(
    State(state): State<AppState>,
    Json(body): Json<AddForImport>,
) -> Result<Json<ImportGuess>, ApiError> {
    let kind = import_kind(&state, body.library_id).await?;
    let item = match (body.item_id, &body.provider_id) {
        (Some(item), _) => {
            let library: Option<i64> =
                sqlx::query_scalar("SELECT library_id FROM item WHERE id = ?")
                    .bind(item)
                    .fetch_optional(&state.db)
                    .await?
                    .flatten();
            if library != Some(body.library_id) {
                return Err(ApiError::BadRequest(
                    "That series or movie isn't in this library.".into(),
                ));
            }
            item
        }
        (None, Some(provider_id)) => add_title(
            &state.db,
            &state.provider,
            body.library_id,
            kind,
            provider_id,
        )
        .await
        .map_err(|e| ApiError::Unavailable(e.to_string()))?,
        (None, None) => {
            return Err(ApiError::BadRequest(
                "Say which series or movie: provider_id or item_id.".into(),
            ));
        }
    };
    Ok(Json(
        imports::guess_as(&state.db, item, &body.relative_path).await?,
    ))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    #[tokio::test]
    async fn work_goes_on_when_the_request_is_dropped() {
        let done = Arc::new(AtomicBool::new(false));
        let flag = done.clone();
        let request = super::to_the_end(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            flag.store(true, Ordering::SeqCst);
        });
        let dropped = tokio::time::timeout(Duration::from_millis(10), request).await;
        assert!(dropped.is_err());
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(done.load(Ordering::SeqCst));
    }
}
