//! Libraries, their roots, layout templates, scans and metadata refreshes.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use cabinet_core::browse::{self, BrowseError, FolderListing, Places};
use cabinet_core::catalog::folders::{self, FolderPage};
use cabinet_core::inbox::Inbox;
use cabinet_core::layout::{self, LayoutExample, LibraryKind, Proposal, Template, TemplatePiece};
use cabinet_core::library::{
    self, Library, LibraryStats, NewRoot, PlacementExample, Root, RootChanges,
};
use cabinet_core::metadata::refresh::RefreshProgress;
use cabinet_core::organize;
use cabinet_core::scan::{self, StoredProbe};
use cabinet_core::tasks::{Kind, Scope, Trigger};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::ApiError;
use super::activity::config_changed;
use super::auth::{ActingUser, Actor, Viewer, for_viewer};
use super::error::ErrorBody;
use super::wanted::present;
use crate::AppState;

fn with_progress(state: &AppState, mut libraries: Vec<Library>) -> Vec<Library> {
    let running = state.scans.all_progress();
    for library in &mut libraries {
        library.refreshing = refreshing(state, library.id);
        for root in &mut library.roots {
            root.scanning = running.get(&root.id).cloned();
        }
    }
    libraries
}

fn refreshing(state: &AppState, library: i64) -> Option<RefreshProgress> {
    state
        .tasks
        .running(Kind::MetadataRefresh, Scope::Library(library))
        .map(RefreshProgress::from)
}

fn kind(kind: &str) -> Result<LibraryKind, ApiError> {
    LibraryKind::parse(kind)
        .ok_or_else(|| ApiError::BadRequest("kind is tv, movies or folders".into()))
}

/// Every library with its roots, file counts and scan state, in the order an admin chose.
#[utoipa::path(get, path = "/libraries", tag = "libraries", responses((status = 200, body = Vec<Library>)))]
pub async fn list_libraries(
    State(state): State<AppState>,
    Actor(actor): Actor,
) -> Result<Json<Vec<Library>>, ApiError> {
    let libraries = library::list(&state.db).await?;
    Ok(Json(for_viewer(
        with_progress(&state, libraries),
        actor.admin,
    )))
}

/// How many titles each library has, their size and how long they take to watch.
#[utoipa::path(get, path = "/libraries/stats", tag = "libraries", responses((status = 200, body = Vec<LibraryStats>)))]
pub async fn library_stats(
    State(state): State<AppState>,
) -> Result<Json<Vec<LibraryStats>>, ApiError> {
    Ok(Json(library::stats(&state.db).await?))
}

#[derive(Deserialize, IntoParams)]
pub struct BrowseQuery {
    /// A folder relative to the library's roots; the top when left out.
    #[serde(default)]
    path: String,
}

/// One folder of a folder library: its subfolders and videos, with the viewer's
/// watch state. Folders with the same path on different roots show as one.
#[utoipa::path(
    get,
    path = "/libraries/{id}/browse",
    tag = "libraries",
    params(("id" = i64, Path), BrowseQuery),
    responses((status = 200, body = FolderPage), (status = 404, body = ErrorBody))
)]
pub async fn browse_library(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Path(id): Path<i64>,
    Query(query): Query<BrowseQuery>,
) -> Result<Json<FolderPage>, ApiError> {
    Ok(Json(
        folders::browse(&state.db, id, &query.path, Some(user)).await?,
    ))
}

#[derive(Deserialize, ToSchema)]
pub struct CreateLibrary {
    name: String,
    /// `tv`, `movies` or `folders`.
    kind: String,
}

#[utoipa::path(
    post,
    path = "/libraries",
    tag = "libraries",
    request_body = CreateLibrary,
    responses((status = 201, body = Library), (status = 400, body = ErrorBody), (status = 409, body = ErrorBody))
)]
pub async fn create_library(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Json(body): Json<CreateLibrary>,
) -> Result<(StatusCode, Json<Library>), ApiError> {
    let created = library::create(&state.db, &body.name, &body.kind).await?;
    let name = Some(created.name.as_str());
    config_changed(&state, actor, "library", "created", created.id, name, &[]).await;
    Ok((StatusCode::CREATED, Json(created)))
}

#[derive(Deserialize, ToSchema)]
pub struct LibraryOrder {
    /// Every library once, first to last.
    library_ids: Vec<i64>,
}

/// Changes the order libraries are listed in, for everyone.
#[utoipa::path(
    put,
    path = "/libraries/order",
    tag = "libraries",
    request_body = LibraryOrder,
    responses((status = 204), (status = 409, body = ErrorBody))
)]
pub async fn reorder_libraries(
    State(state): State<AppState>,
    Json(body): Json<LibraryOrder>,
) -> Result<StatusCode, ApiError> {
    library::reorder(&state.db, &body.library_ids).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct RenameLibrary {
    name: Option<String>,
    /// The library's inbox folder, outside every library folder; empty to have none.
    inbox_path: Option<String>,
    /// How the inbox hands files over: `hardlink` (copies when it can't), `copy` or `move`.
    inbox_transfer: Option<cabinet_core::organize::TransferMode>,
    /// Whether the inbox adds a series or movie that isn't in the library yet,
    /// when the metadata provider is sure of it.
    inbox_adds: Option<bool>,
    /// The layout the library's folders follow. No file is renamed until Organise is run.
    layout_template: Option<String>,
    /// The writable folder of the library new series and movies go to.
    new_items_root_id: Option<i64>,
    /// The quality profile titles get when they're requested or added by hand, or null
    /// for none. Titles already in the library keep theirs.
    #[schema(value_type = Option<i64>)]
    #[serde(default, deserialize_with = "present")]
    quality_profile_id: Option<Option<i64>>,
}

#[utoipa::path(
    patch,
    path = "/libraries/{id}",
    tag = "libraries",
    params(("id" = i64, Path)),
    request_body = RenameLibrary,
    responses((status = 200, body = Library), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody))
)]
pub async fn rename_library(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path(id): Path<i64>,
    Json(body): Json<RenameLibrary>,
) -> Result<Json<Library>, ApiError> {
    let mut fields = Vec::new();
    let mut changed = library::get(&state.db, id).await?;
    if let Some(name) = &body.name {
        changed = library::rename(&state.db, id, name).await?;
        fields.push("name");
    }
    if let Some(inbox) = &body.inbox_path {
        changed = library::set_inbox(&state.db, id, Some(inbox)).await?;
        fields.push("inbox_path");
    }
    if body.inbox_transfer.is_some() || body.inbox_adds.is_some() {
        changed =
            library::set_inbox_options(&state.db, id, body.inbox_transfer, body.inbox_adds).await?;
        if body.inbox_transfer.is_some() {
            fields.push("inbox_transfer");
        }
        if body.inbox_adds.is_some() {
            fields.push("inbox_adds");
        }
    }
    if let Some(template) = &body.layout_template {
        changed = library::set_layout(&state.db, id, template).await?;
        fields.push("layout_template");
    }
    if let Some(root) = body.new_items_root_id {
        changed = library::set_new_items_root(&state.db, id, root).await?;
        fields.push("new_items_root_id");
    }
    if let Some(profile) = body.quality_profile_id {
        changed = library::set_quality_profile(&state.db, id, profile).await?;
        fields.push("quality_profile_id");
    }
    if !fields.is_empty() {
        let name = Some(changed.name.as_str());
        config_changed(&state, actor, "library", "changed", id, name, &fields).await;
    }
    Ok(Json(with_progress(&state, vec![changed]).remove(0)))
}

/// A library's inbox, and the videos in it that need a person.
#[utoipa::path(
    get,
    path = "/libraries/{id}/inbox",
    tag = "libraries",
    params(("id" = i64, Path)),
    responses((status = 200, body = Inbox), (status = 404, body = ErrorBody))
)]
pub async fn library_inbox(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Inbox>, ApiError> {
    library::get(&state.db, id).await?;
    Ok(Json(cabinet_core::inbox::state(&state.db, id).await?))
}

#[derive(Serialize, ToSchema)]
pub struct InboxCheckStarted {
    /// False when a check was already running; one more runs after it.
    started: bool,
}

/// Looks in a library's inbox now, and again at what needed attention.
#[utoipa::path(
    post,
    path = "/libraries/{id}/inbox/check",
    tag = "libraries",
    params(("id" = i64, Path)),
    responses((status = 202, body = InboxCheckStarted), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn check_inbox(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<(StatusCode, Json<InboxCheckStarted>), ApiError> {
    if library::get(&state.db, id).await?.inbox_path.is_none() {
        return Err(ApiError::BadRequest("This library has no inbox.".into()));
    }
    let started = state
        .tasks
        .request(Kind::Inbox, Scope::Library(id), Trigger::Manual)
        .await?;
    Ok((StatusCode::ACCEPTED, Json(InboxCheckStarted { started })))
}

/// Deletes an empty library. Its folders must be removed first.
#[utoipa::path(
    delete,
    path = "/libraries/{id}",
    tag = "libraries",
    params(("id" = i64, Path)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody))
)]
pub async fn delete_library(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let name = library::get(&state.db, id).await?.name;
    library::delete(&state.db, id).await?;
    config_changed(&state, actor, "library", "removed", id, Some(&name), &[]).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct AddRoot {
    /// Absolute path on the server.
    path: String,
    /// Media Cabinet never writes here. Always true in a folder library.
    #[serde(default)]
    read_only: bool,
    layout_template: String,
    /// New series and movies of the library go here.
    #[serde(default)]
    new_items: bool,
}

/// Adds a folder to a library and starts its first scan.
#[utoipa::path(
    post,
    path = "/libraries/{id}/roots",
    tag = "libraries",
    params(("id" = i64, Path)),
    request_body = AddRoot,
    responses(
        (status = 201, body = Root),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody)
    )
)]
pub async fn add_root(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path(id): Path<i64>,
    Json(body): Json<AddRoot>,
) -> Result<(StatusCode, Json<Root>), ApiError> {
    let mut root = library::add_root(
        &state.db,
        id,
        NewRoot {
            path: &body.path,
            read_only: body.read_only,
            layout_template: &body.layout_template,
            new_items: body.new_items,
        },
    )
    .await?;
    config_changed(
        &state,
        actor,
        "root",
        "created",
        root.id,
        Some(&root.path),
        &[],
    )
    .await;
    state.scans.request(root.id, Trigger::Added).await?;
    root.scanning = state.scans.progress(root.id);
    Ok((StatusCode::CREATED, Json(root)))
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateRoot {
    /// Media Cabinet never writes here. Turning it off makes the root writable.
    read_only: Option<bool>,
    /// The folder's own layout: a part that differs from the library's becomes an override.
    layout_template: Option<String>,
    /// True takes the part up to the series or movie folder from the library; false keeps
    /// the current one as the folder's own. Read-only folders always keep their own.
    inherit_top: Option<bool>,
    /// The same for the part below that folder.
    inherit_file: Option<bool>,
}

/// Changes whether a root is read-only, or its layout. The folder new items go
/// to is the library's `new_items_root_id`.
#[utoipa::path(
    patch,
    path = "/roots/{id}",
    tag = "libraries",
    params(("id" = i64, Path)),
    request_body = UpdateRoot,
    responses((status = 200, body = Root), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn update_root(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path(id): Path<i64>,
    Json(body): Json<UpdateRoot>,
) -> Result<Json<Root>, ApiError> {
    let given = [
        ("read_only", body.read_only.is_some()),
        ("layout_template", body.layout_template.is_some()),
        ("inherit_top", body.inherit_top.is_some()),
        ("inherit_file", body.inherit_file.is_some()),
    ];
    let fields: Vec<&str> = given.iter().filter(|f| f.1).map(|f| f.0).collect();
    let mut root = library::update_root(
        &state.db,
        id,
        RootChanges {
            read_only: body.read_only,
            layout_template: body.layout_template.as_deref(),
            inherit_top: body.inherit_top,
            inherit_file: body.inherit_file,
        },
    )
    .await?;
    config_changed(
        &state,
        actor,
        "root",
        "changed",
        id,
        Some(&root.path),
        &fields,
    )
    .await;
    root.scanning = state.scans.progress(root.id);
    Ok(Json(root))
}

/// Removes a folder from its library. Refused while its files are linked to items.
#[utoipa::path(
    delete,
    path = "/roots/{id}",
    tag = "libraries",
    params(("id" = i64, Path)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody))
)]
pub async fn remove_root(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    if state.scans.progress(id).is_some() {
        return Err(ApiError::Conflict("Wait for the scan to finish.".into()));
    }
    let path = library::root(&state.db, id).await?.path;
    library::remove_root(&state.db, id).await?;
    config_changed(&state, actor, "root", "removed", id, Some(&path), &[]).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
pub struct ScanStarted {
    /// False when a scan was already running; one more runs after it.
    started: bool,
}

/// Scans a root now.
#[utoipa::path(
    post,
    path = "/roots/{id}/scan",
    tag = "libraries",
    params(("id" = i64, Path)),
    responses((status = 202, body = ScanStarted), (status = 404, body = ErrorBody))
)]
pub async fn scan_root(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<(StatusCode, Json<ScanStarted>), ApiError> {
    library::root(&state.db, id).await?;
    let started = state.scans.request(id, Trigger::Manual).await?;
    Ok((StatusCode::ACCEPTED, Json(ScanStarted { started })))
}

#[derive(Serialize, ToSchema)]
pub struct RefreshStarted {
    /// False when a refresh was already running; one more runs after it.
    started: bool,
}

/// Fetches the metadata of every series and movie in a library from its provider
/// again, with ratings when OMDb is set up. Runs as a task; progress shows on the
/// library as `refreshing`.
#[utoipa::path(
    post,
    path = "/libraries/{id}/refresh",
    tag = "libraries",
    params(("id" = i64, Path)),
    responses(
        (status = 202, body = RefreshStarted),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn refresh_library(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<(StatusCode, Json<RefreshStarted>), ApiError> {
    let library = library::get(&state.db, id).await?;
    if library.kind == "folders" {
        return Err(ApiError::BadRequest(
            "A folder library has no metadata to refresh.".into(),
        ));
    }
    if !state.provider.is_configured() {
        return Err(ApiError::Unavailable(
            cabinet_core::metadata::MetadataError::NotConfigured.to_string(),
        ));
    }
    let started = state
        .tasks
        .request(Kind::MetadataRefresh, Scope::Library(id), Trigger::Manual)
        .await?;
    Ok((StatusCode::ACCEPTED, Json(RefreshStarted { started })))
}

#[derive(Serialize, ToSchema)]
pub struct ThumbnailsStarted {
    /// False when it has to wait: another of this library's is running or queued.
    started: bool,
}

/// Extracts a frame from each movie and folder video with no artwork and no
/// thumbnail yet, and tries again those that failed before. Runs as a task, one
/// heavy task at a time, and waits while anything is being transcoded.
#[utoipa::path(
    post,
    path = "/libraries/{id}/thumbnails",
    tag = "libraries",
    params(("id" = i64, Path)),
    responses(
        (status = 202, body = ThumbnailsStarted),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody)
    )
)]
pub async fn generate_thumbnails(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<(StatusCode, Json<ThumbnailsStarted>), ApiError> {
    let library = library::get(&state.db, id).await?;
    if library.kind == "tv" {
        return Err(ApiError::BadRequest(
            "Episodes don't show thumbnails yet.".into(),
        ));
    }
    let started = state
        .tasks
        .request(Kind::Thumbnails, Scope::Library(id), Trigger::Manual)
        .await?;
    Ok((StatusCode::ACCEPTED, Json(ThumbnailsStarted { started })))
}

#[derive(Deserialize, ToSchema)]
pub struct ProposeTemplate {
    path: String,
    /// `tv`, `movies` or `folders`.
    kind: String,
}

#[derive(Serialize, ToSchema)]
pub struct FolderProposal {
    /// The folder, resolved.
    path: String,
    #[serde(flatten)]
    proposal: Proposal,
    pieces: Vec<TemplatePiece>,
}

/// Checks a folder can be added and proposes a layout template from what's in it.
#[utoipa::path(
    post,
    path = "/folders/propose",
    tag = "libraries",
    request_body = ProposeTemplate,
    responses((status = 200, body = FolderProposal), (status = 400, body = ErrorBody), (status = 409, body = ErrorBody))
)]
pub async fn propose_template(
    State(state): State<AppState>,
    Json(body): Json<ProposeTemplate>,
) -> Result<Json<FolderProposal>, ApiError> {
    let kind = kind(&body.kind)?;
    let path = library::check_folder(&state.db, &body.path, None).await?;
    let walk_path = path.clone();
    let walk = tokio::task::spawn_blocking(move || cabinet_core::scan::walk(&walk_path))
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?
        .map_err(|e| ApiError::BadRequest(format!("Can't read that folder: {e}")))?;
    let paths: Vec<String> = walk.files.into_iter().map(|f| f.relative_path).collect();
    let proposal = cabinet_core::layout::propose(&paths, kind);
    let pieces = Template::parse(&proposal.template, kind)
        .map(|t| t.pieces())
        .unwrap_or_default();
    Ok(Json(FolderProposal {
        path: path.to_string_lossy().into_owned(),
        proposal,
        pieces,
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct CheckTemplate {
    template: String,
    /// `tv`, `movies` or `folders`.
    kind: String,
    /// Uses this library's files as the examples, when it has any matched.
    library_id: Option<i64>,
    /// Only this root's files; needs `library_id`.
    root_id: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub struct TemplateCheck {
    valid: bool,
    /// What's wrong, when it isn't valid.
    error: Option<String>,
    /// The normalised template, when valid.
    template: Option<String>,
    pieces: Vec<TemplatePiece>,
    /// Files placed by the template as a new item, when valid: the library's own when
    /// asked for and it has any, samples otherwise.
    examples: Vec<LayoutExample>,
    /// The examples are the library's own files.
    real_files: bool,
}

/// Validates a layout template and splits it for display, for live editing.
#[utoipa::path(
    post,
    path = "/templates/check",
    tag = "libraries",
    request_body = CheckTemplate,
    responses((status = 200, body = TemplateCheck), (status = 400, body = ErrorBody))
)]
pub async fn check_template(
    State(state): State<AppState>,
    Json(body): Json<CheckTemplate>,
) -> Result<Json<TemplateCheck>, ApiError> {
    let kind = kind(&body.kind)?;
    Ok(Json(match Template::parse(&body.template, kind) {
        Ok(t) => {
            let real = match body.library_id {
                Some(library) => {
                    organize::layout_examples(&state.db, &t, library, body.root_id).await?
                }
                None => Vec::new(),
            };
            TemplateCheck {
                valid: true,
                error: None,
                template: Some(t.source()),
                pieces: t.pieces(),
                real_files: !real.is_empty(),
                examples: if real.is_empty() {
                    layout::examples(&t, kind)
                } else {
                    real
                },
            }
        }
        Err(e) => TemplateCheck {
            valid: false,
            error: Some(e.0),
            template: None,
            pieces: Vec::new(),
            examples: Vec::new(),
            real_files: false,
        },
    }))
}

impl From<BrowseError> for ApiError {
    fn from(err: BrowseError) -> Self {
        match err {
            BrowseError::Invalid(m) => ApiError::BadRequest(m),
            BrowseError::Db(e) => ApiError::Internal(e.to_string()),
        }
    }
}

#[derive(Deserialize, IntoParams)]
pub struct FoldersQuery {
    /// Absolute path; defaults to the top (`/`).
    #[serde(default)]
    path: String,
    /// Also list the videos in it.
    #[serde(default)]
    videos: bool,
}

/// What's in a server folder, for picking a folder or video: its subfolders
/// (and videos if asked), each library folder and inbox among them marked.
#[utoipa::path(
    get,
    path = "/folders",
    tag = "libraries",
    params(FoldersQuery),
    responses((status = 200, body = FolderListing), (status = 400, body = ErrorBody))
)]
pub async fn list_folders(
    State(state): State<AppState>,
    Query(query): Query<FoldersQuery>,
) -> Result<Json<FolderListing>, ApiError> {
    Ok(Json(
        browse::list(&state.db, &query.path, query.videos).await?,
    ))
}

/// Places to start browsing the server's files: the volumes mounted into the
/// container (or the disks, outside one), home, the top, and every library
/// folder and inbox, with the space left where it's known.
#[utoipa::path(
    get,
    path = "/folders/places",
    tag = "libraries",
    responses((status = 200, body = Places))
)]
pub async fn folder_places(State(state): State<AppState>) -> Result<Json<Places>, ApiError> {
    Ok(Json(browse::places(&state.db, state.cache.clone()).await?))
}

/// Where the next file for a series in this library would go, under each write policy.
#[utoipa::path(
    get,
    path = "/libraries/{id}/placement-example",
    tag = "libraries",
    params(("id" = i64, Path)),
    responses((status = 200, body = Option<PlacementExample>), (status = 404, body = ErrorBody))
)]
pub async fn placement_example(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Option<PlacementExample>>, ApiError> {
    Ok(Json(library::placement_example(&state.db, id).await?))
}

/// What the last probe found in a file: its streams in order, the container and
/// duration, any probe error, and the sidecars next to it.
#[utoipa::path(
    get,
    path = "/files/{id}/probe",
    tag = "libraries",
    params(("id" = i64, Path)),
    responses((status = 200, body = StoredProbe), (status = 404, body = ErrorBody))
)]
pub async fn file_probe(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<StoredProbe>, ApiError> {
    scan::stored_probe(&state.db, id)
        .await?
        .map(Json)
        .ok_or(ApiError::NotFound)
}
