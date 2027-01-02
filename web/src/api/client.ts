import type { components } from './schema'

type Schemas = components['schemas']
export type Health = Schemas['Health']
export type Home = Schemas['Home']
export type HomeLibrary = Schemas['HomeLibrary']
export type SeriesSummary = Schemas['SeriesSummary']
export type SeriesDetail = Schemas['SeriesDetail']
export type EpisodeList = Schemas['EpisodeList']
export type Episode = Schemas['Episode']
export type EpisodeRef = Schemas['EpisodeRef']
export type EpisodeNumber = Schemas['EpisodeNumber']
export type NowPlaying = Schemas['NowPlaying']
export type NowPlayingStream = Schemas['NowPlayingStream']
export type MonitorPage = Schemas['MonitorPage']
export type MonitorSample = Schemas['Sample']
export type PlayerState = Schemas['PlayerState']
export type ContinueItem = Schemas['ContinueItem']
export type ComingUp = Schemas['ComingUp']
export type LinkedFile = Schemas['LinkedFile']
export type Acquisition = Schemas['Acquisition']
export type AcquisitionState = Schemas['AcquisitionState']
export type Problem = Schemas['Problem']
export type RequestScope = Schemas['RequestScope']
export type RequestState = Schemas['RequestState']
export type RequestThread = Schemas['RequestThread']
export type RequestComment = Schemas['RequestComment']
export type TitleRequest = Schemas['TitleRequest']
export type RequestableTitle = Schemas['RequestableTitle']
export type FlagReason = Schemas['FlagReason']
export type FlagState = Schemas['FlagState']
export type FlaggedItem = Schemas['FlaggedItem']
export type FlagReport = Schemas['FlagReport']
export type NewReport = Schemas['NewReport']
export type FeedbackConversation = Schemas['FeedbackConversation']
export type FeedbackKind = Schemas['FeedbackKind']
export type FeedbackMessage = Schemas['FeedbackMessage']
export type FeedbackState = Schemas['FeedbackState']
export type FeedbackThread = Schemas['FeedbackThread']
export type NewFeedback = Schemas['NewFeedback']
export type View = Schemas['View']
export type Presence = Schemas['Presence']
export type ReleaseState = Schemas['ReleaseState']
export type Library = Schemas['Library']
export type Root = Schemas['Root']
export type TemplatePiece = Schemas['TemplatePiece']
export type FolderProposal = Schemas['FolderProposal']
export type TemplateCheck = Schemas['TemplateCheck']
export type LayoutExample = Schemas['LayoutExample']
export type FolderListing = Schemas['FolderListing']
export type PathEntry = Schemas['PathEntry']
export type PathMark = Schemas['PathMark']
export type Place = Schemas['Place']
export type Places = Schemas['Places']
export type PlacementExample = Schemas['PlacementExample']
export type ScanProgress = Schemas['ScanProgress']
export type RefreshProgress = Schemas['RefreshProgress']
export type ReviewQueue = Schemas['ReviewQueue']
export type FolderReview = Schemas['FolderReview']
export type FileReview = Schemas['FileReview']
export type IgnoredFolder = Schemas['IgnoredFolder']
export type Candidate = Schemas['Candidate']
export type SearchResult = Schemas['SearchResult']
export type PathPiece = Schemas['PathPiece']
export type MovieSummary = Schemas['MovieSummary']
export type MovieDetail = Schemas['MovieDetail']
export type SearchResults = Schemas['SearchResults']
export type ImportReport = Schemas['ImportReport']
export type WantedPage = Schemas['WantedPage']
export type WantedItem = Schemas['WantedItem']
export type AcquisitionsPage = Schemas['AcquisitionsPage']
export type ItemAcquisition = Schemas['ItemAcquisition']
export type CalendarEntry = Schemas['CalendarEntry']
export type QualityProfile = Schemas['QualityProfile']
export type MonitorMode = Schemas['MonitorMode']
export type ApiKey = Schemas['ApiKey']
export type NewApiKey = Schemas['NewApiKey']
export type Webhook = Schemas['Webhook']
export type NewWebhook = Schemas['NewWebhook']
export type Plugin = Schemas['Plugin']
export type NewPlugin = Schemas['NewPlugin']
export type PluginSetting = Schemas['PluginSetting']
export type PluginSettingsSaved = Schemas['PluginSettingsSaved']
export type FetcherResult = Schemas['FetcherResult']
export type FetcherCovers = Schemas['FetcherCovers']
export type FoundEpisode = Schemas['FoundEpisode']
export type FoundResults = Schemas['FoundResults']
export type PickedEpisode = Schemas['PickedEpisode']
export type AcquisitionGroupCounts = Schemas['AcquisitionGroupCounts']
export type MovePlan = Schemas['MovePlan']
export type PlannedMove = Schemas['PlannedMove']
export type OrganizeGroup = Schemas['OrganizeGroup']
export type OrganizePreview = Schemas['OrganizePreview']
export type OrganizeApplied = Schemas['OrganizeApplied']
export type FailedMove = Schemas['FailedMove']
export type FailedFolder = Schemas['FailedFolder']
export type Inbox = Schemas['Inbox']
export type ImportListing = Schemas['ImportListing']
export type ImportGroup = Schemas['ImportGroup']
export type ImportRow = Schemas['ImportRow']
export type PlannedEpisode = Schemas['PlannedEpisode']
export type PlanImportAs = Schemas['PlanImportAs']
export type ImportCandidate = Schemas['ImportCandidate']
export type ImportGuess = Schemas['ImportGuess']
export type ImportResult = Schemas['ImportResult']
export type TransferMode = Schemas['TransferMode']
export type Naming = Schemas['Naming']
export type InboxReview = Schemas['InboxReview']
export type TitleCandidate = Schemas['TitleCandidate']
export type ImportSubtitle = Schemas['ImportSubtitle']
export type SubtitleChoice = Schemas['SubtitleChoice']
export type Extra = Schemas['Extra']
export interface ImportFile {
  path: string
  items: number[]
  mode: TransferMode
  naming: Naming
  replace?: boolean
  dry_run: boolean
  /** The subtitles to bring, named by language; left out, those named after the video. */
  subtitles?: SubtitleChoice[]
  /** A movie's part; 0 for none. Left out, read from the name. */
  part?: number
}
/** One of these: what Organise looks at. */
export type OrganizeScope = { library_id: number } | { root_id: number } | { item_id: number }
export type FolderRename = Schemas['FolderRename']
export type User = Schemas['User']
export type Role = Schemas['Role']
export type UserStatus = Schemas['UserStatus']
export type ManagedUser = Schemas['ManagedUser']
export type Invite = Schemas['Invite']
export type NewLink = Schemas['NewLink']
export type LinkInfo = Schemas['LinkInfo']
export type Login = Schemas['Login']
export type MySignIn = Schemas['MySignIn']
export type ProviderButton = Schemas['ProviderButton']
export type Device = Schemas['Device']
export type PairingRequest = Schemas['PairingRequest']
export type ProviderView = Schemas['ProviderView']
export type ProviderInput = Schemas['ProviderInput']
export type ProviderKind = Schemas['Kind']
export type SignInSettings = Schemas['SignInSettings']
export type CheckReport = Schemas['CheckReport']
export type TestReport = Schemas['TestReport']
export type Note = Schemas['Note']
export type Confirmation = Schemas['Confirmation']
export type AuthStatus = Schemas['AuthStatus']
export type ServerSettings = Schemas['ServerSettings']
export type ServerSettingsChanges = Schemas['ServerSettingsChanges']
export type Motd = Schemas['Motd']
export type MotdTone = Schemas['MotdTone']
export type UpdatesView = Schemas['UpdatesView']
export type Transcoding = Schemas['Transcoding']
export type TranscodingChanges = Schemas['TranscodingChanges']
export type Measurement = Schemas['Measurement']
export type Release = Schemas['Release']
export type UpdaterStatus = Schemas['UpdaterStatus']
export type UpdaterState = Schemas['UpdaterState']
export type UpdateOutcome = Schemas['UpdateOutcome']
export type ItemWatch = Schemas['ItemWatch']
export type Playlist = Schemas['Playlist']
export type PlaylistInput = Schemas['PlaylistInput']
export type Version = Schemas['Version']
export type PlayPlan = Schemas['PlayPlan']
type PickedTracks = Schemas['PickedTracks']
export type StreamStats = Schemas['StreamStats']
export type ClientCaps = Schemas['ClientCaps']
export type PlayContext = Schemas['PlayContext']
export type ItemView = Schemas['ItemView']
export type OrderingNumber = Schemas['OrderingNumber']
export type EventRecord = Schemas['EventRecord']
export type StoredProbe = Schemas['StoredProbe']
export type StoredStream = Schemas['StoredStream']
export type ActivityEntry = Schemas['ActivityEntry']
export type ItemRef = Schemas['ItemRef']
export type ActivityPage = Schemas['ActivityPage']
export type About = Schemas['About']
export type Credit = Schemas['Credit']
export type Rating = Schemas['Rating']
export type PersonDetail = Schemas['PersonDetail']
export type PersonCredit = Schemas['PersonCredit']
export type LibraryKind = 'tv' | 'movies' | 'folders'
export type FolderPage = Schemas['FolderPage']
export type FolderVideo = Schemas['FolderVideo']
export type TaskSummary = Schemas['TaskSummary']
export type TaskDetail = Schemas['TaskDetail']
export type TaskPage = Schemas['TaskPage']
export type Schedule = Schemas['Schedule']
export type GapSeries = Schemas['GapSeries']
export type WatchStats = Schemas['WatchStats']
export type LibraryStats = Schemas['LibraryStats']
export type MissingFiles = Schemas['MissingFiles']
export type MissingFile = Schemas['MissingFile']
export type Attention = Schemas['Attention']

export type PlayChoice = components['schemas']['Choice']

export interface WebhookInput {
  name?: string
  url?: string
  event_types?: string[]
  enabled?: boolean
  from_start?: boolean
}

export interface TasksQuery {
  kind?: string
  state?: string
  limit?: number
}

export interface ActivityQuery {
  kinds?: string
  library_id?: number
  item_id?: number
  user_id?: number
  before?: string
  limit?: number
}

function query(q: object) {
  const params = new URLSearchParams()
  for (const [k, v] of Object.entries(q)) {
    if (v !== undefined) {
      params.set(k, String(v))
    }
  }
  return params.toString()
}

export interface WantedQuery {
  reason?: 'absent' | 'offline' | 'upgrade'
  series_id?: number
  library_id?: number
  /** False to leave out items a tool is fetching; true for only those. */
  in_progress?: boolean
  limit?: number
  offset?: number
}

export interface ItemEdit {
  title?: string
  year?: number | null
  overview?: string
  lock?: boolean
}

export interface NewRoot {
  path: string
  read_only: boolean
  layout_template: string
  /** Makes it the folder new series and movies go to. */
  new_items: boolean
}

export interface RootChanges {
  read_only?: boolean
  layout_template?: string
  /** Takes the part up to the item folder from the library, or keeps it as its own. */
  inherit_top?: boolean
  inherit_file?: boolean
}

export class ApiError extends Error {
  readonly status: number

  constructor(status: number, message: string) {
    super(message)
    this.status = status
  }
}

/** The URL of an item's artwork, if it has that kind. */
export function artworkUrl(
  item: { id: number; artwork: string[] },
  kind: 'poster' | 'backdrop' | 'thumbnail' | 'still',
) {
  return item.artwork.includes(kind) ? `/api/artwork/${item.id}/${kind}` : null
}

export function personPhotoUrl(person: { id: number; has_photo: boolean }) {
  return person.has_photo ? `/api/people/${person.id}/photo` : null
}

/** Fired when the session has ended (signed out elsewhere, expired). */
export const SIGNED_OUT_EVENT = 'mc:signed-out'

async function request<T>(
  method: string,
  path: string,
  body?: unknown,
  init: RequestInit = {},
): Promise<T> {
  const res = await fetch(path, {
    method,
    headers: body === undefined ? undefined : { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
    ...init,
  })
  if (res.status === 401 && !path.startsWith('/api/auth/')) {
    window.dispatchEvent(new Event(SIGNED_OUT_EVENT))
  }
  if (!res.ok) {
    const detail = await res.json().catch(() => null)
    throw new ApiError(res.status, detail?.error ?? `${method} ${path}: ${res.status}`)
  }
  if (res.status === 204) {
    return undefined as T
  }
  return res.json() as Promise<T>
}

export const api = {
  health: () => request<Health>('GET', '/api/health'),
  home: () => request<Home>('GET', '/api/home'),
  series: (library?: number) =>
    request<SeriesSummary[]>('GET', `/api/series${library ? `?library=${library}` : ''}`),
  seriesDetail: (id: number) => request<SeriesDetail>('GET', `/api/series/${id}`),
  episodes: (id: number, view?: string | null) =>
    request<EpisodeList>(
      'GET',
      `/api/series/${id}/episodes${view ? `?view=${encodeURIComponent(view)}` : ''}`,
    ),
  setView: (id: number, view: string) => request<void>('PUT', `/api/series/${id}/view`, { view }),
  setMonitored: (itemId: number, monitored: boolean) =>
    request<void>('PUT', `/api/items/${itemId}/monitor`, { monitored }),

  libraries: () => request<Library[]>('GET', '/api/libraries'),
  libraryStats: () => request<LibraryStats[]>('GET', '/api/libraries/stats'),
  browseLibrary: (id: number, path: string) =>
    request<FolderPage>('GET', `/api/libraries/${id}/browse?path=${encodeURIComponent(path)}`),
  createLibrary: (name: string, kind: LibraryKind) =>
    request<Library>('POST', '/api/libraries', { name, kind }),
  /** Every library's ID, first to last. */
  reorderLibraries: (ids: number[]) =>
    request<void>('PUT', '/api/libraries/order', { library_ids: ids }),
  renameLibrary: (id: number, name: string) =>
    request<Library>('PATCH', `/api/libraries/${id}`, { name }),
  setLibraryLayout: (id: number, template: string) =>
    request<Library>('PATCH', `/api/libraries/${id}`, { layout_template: template }),
  /** The writable folder new series and movies go to. */
  setNewItemsRoot: (id: number, rootId: number) =>
    request<Library>('PATCH', `/api/libraries/${id}`, { new_items_root_id: rootId }),
  /** What titles get when they're requested or added by hand; null for none. */
  setLibraryQualityProfile: (id: number, profileId: number | null) =>
    request<Library>('PATCH', `/api/libraries/${id}`, { quality_profile_id: profileId }),
  /** An empty path clears the inbox. */
  setInbox: (id: number, path: string) =>
    request<Library>('PATCH', `/api/libraries/${id}`, { inbox_path: path }),
  /** How the inbox hands files over, and whether it adds titles that aren't in the library. */
  setInboxOptions: (id: number, options: { inbox_transfer?: TransferMode; inbox_adds?: boolean }) =>
    request<Library>('PATCH', `/api/libraries/${id}`, options),
  inbox: (id: number) => request<Inbox>('GET', `/api/libraries/${id}/inbox`),
  checkInbox: (id: number) =>
    request<{ started: boolean }>('POST', `/api/libraries/${id}/inbox/check`),
  deleteLibrary: (id: number) => request<void>('DELETE', `/api/libraries/${id}`),
  refreshLibrary: (id: number) =>
    request<{ started: boolean }>('POST', `/api/libraries/${id}/refresh`),
  generateThumbnails: (id: number) =>
    request<{ started: boolean }>('POST', `/api/libraries/${id}/thumbnails`),
  tasks: (q: TasksQuery = {}) => request<TaskPage>('GET', `/api/tasks?${query(q)}`),
  task: (id: number) => request<TaskDetail>('GET', `/api/tasks/${id}`),
  schedules: () => request<Schedule[]>('GET', '/api/tasks/schedules'),
  /** Runs a kind of task on every folder or library it applies to. */
  runTasks: (kind: string) => request<{ requested: number }>('POST', '/api/tasks/run', { kind }),
  gaps: () => request<GapSeries[]>('GET', '/api/gaps'),
  missingFiles: () => request<MissingFiles>('GET', '/api/missing-files'),
  cancelTask: (id: number) => request<void>('POST', `/api/tasks/${id}/cancel`),
  addRoot: (libraryId: number, root: NewRoot) =>
    request<Root>('POST', `/api/libraries/${libraryId}/roots`, root),
  updateRoot: (id: number, changes: RootChanges) =>
    request<Root>('PATCH', `/api/roots/${id}`, changes),
  removeRoot: (id: number) => request<void>('DELETE', `/api/roots/${id}`),
  scanRoot: (id: number) => request<{ started: boolean }>('POST', `/api/roots/${id}/scan`),
  propose: (path: string, kind: LibraryKind) =>
    request<FolderProposal>('POST', '/api/folders/propose', { path, kind }),
  /** With a library, the examples are its own files, or those of one of its roots. */
  checkTemplate: (
    template: string,
    kind: LibraryKind,
    files: { library_id?: number; root_id?: number } = {},
  ) => request<TemplateCheck>('POST', '/api/templates/check', { template, kind, ...files }),
  /** Where to start browsing: mounted volumes or disks, home, library folders, inboxes. */
  folderPlaces: () => request<Places>('GET', '/api/folders/places'),
  /** A server folder's subfolders, and its videos when `videos`. */
  folders: (path: string, videos = false) =>
    request<FolderListing>(
      'GET',
      `/api/folders?path=${encodeURIComponent(path)}${videos ? '&videos=true' : ''}`,
    ),
  review: () => request<ReviewQueue>('GET', '/api/review'),
  acceptCandidate: (id: number, pin: boolean) =>
    request<void>('POST', `/api/review/candidates/${id}/accept`, { pin }),
  rejectCandidate: (id: number) => request<void>('POST', `/api/review/candidates/${id}/reject`),
  linkFile: (fileId: number, itemIds: number[], pin: boolean) =>
    request<void>('POST', `/api/files/${fileId}/link`, { item_ids: itemIds, pin }),
  ignoreFile: (fileId: number) => request<void>('POST', `/api/files/${fileId}/ignore`),
  /** The file isn't that item; scans won't link them again. */
  unlinkFile: (fileId: number, itemId: number) =>
    request<void>('DELETE', `/api/files/${fileId}/links/${itemId}`),
  /** Makes a file the one that plays first. */
  preferFile: (fileId: number, itemId: number) =>
    request<void>('PUT', `/api/files/${fileId}/links/${itemId}/preferred`),
  /** From the disk, with its subtitles. */
  deleteFile: (fileId: number) => request<void>('DELETE', `/api/files/${fileId}`),
  setEdition: (fileId: number, itemId: number, edition: string | null) =>
    request<void>('PATCH', `/api/files/${fileId}/links/${itemId}`, { edition }),
  identifyFolder: (rootId: number, folderPath: string, providerId: string) =>
    request<void>('POST', '/api/review/folders/identify', {
      root_id: rootId,
      folder_path: folderPath,
      provider_id: providerId,
    }),
  /** Ignores the folder's files, and any that appear in it later. */
  ignoreFolder: (rootId: number, folderPath: string) =>
    request<void>('POST', '/api/review/folders/ignore', {
      root_id: rootId,
      folder_path: folderPath,
    }),
  ignoredFolders: () => request<IgnoredFolder[]>('GET', '/api/review/ignored'),
  /** Imports a waiting inbox file as the inbox would, by the library's transfer setting. */
  importInboxFile: (id: number, items: number[], replace: boolean) =>
    request<ImportResult>('POST', `/api/review/inbox/${id}/import`, { items, replace }),
  ignoreInboxFile: (id: number) => request<void>('POST', `/api/review/inbox/${id}/ignore`),
  unignoreFolder: (id: number) => request<void>('DELETE', `/api/review/ignored/${id}`),
  searchMetadata: (kind: LibraryKind, query: string, year?: number | null) =>
    request<SearchResult[]>(
      'GET',
      `/api/metadata/search?kind=${kind}&query=${encodeURIComponent(query)}${year ? `&year=${year}` : ''}`,
    ),
  movies: (library?: number) =>
    request<MovieSummary[]>('GET', `/api/movies${library ? `?library=${library}` : ''}`),
  movieDetail: (id: number) => request<MovieDetail>('GET', `/api/movies/${id}`),
  about: (id: number) => request<About>('GET', `/api/items/${id}/about`),
  person: (id: number) => request<PersonDetail>('GET', `/api/people/${id}`),
  search: (q: string) => request<SearchResults>('GET', `/api/search?q=${encodeURIComponent(q)}`),
  /** Everything about one item, including its number in every ordering. */
  item: (id: number) => request<ItemView>('GET', `/api/items/${id}`),
  itemEvents: (id: number) => request<EventRecord[]>('GET', `/api/items/${id}/events`),
  fileProbe: (fileId: number) => request<StoredProbe>('GET', `/api/files/${fileId}/probe`),
  editItem: (id: number, edit: ItemEdit) => request<void>('PATCH', `/api/items/${id}`, edit),
  setLocks: (id: number, fields: string[]) =>
    request<void>('PUT', `/api/items/${id}/locks`, { fields }),
  refreshItem: (id: number) => request<ImportReport>('POST', `/api/items/${id}/refresh`),
  setMatchOrdering: (seriesId: number, view: string | null) =>
    request<void>('PUT', `/api/series/${seriesId}/match-ordering`, { view }),
  rematchSeries: (seriesId: number, providerId: string) =>
    request<ImportReport>('POST', `/api/series/${seriesId}/rematch`, { provider_id: providerId }),
  rescanSeries: (seriesId: number) => request<void>('POST', `/api/series/${seriesId}/rescan`),
  /** What tools report about getting items, wanted or not. */
  acquisitions: (limit: number) =>
    request<AcquisitionsPage>('GET', `/api/acquisitions?limit=${limit}`),
  wanted: (q: WantedQuery = {}) => request<WantedPage>('GET', `/api/wanted?${query(q)}`),
  calendar: (from: number, to: number) =>
    request<CalendarEntry[]>('GET', `/api/calendar?from=${from}&to=${to}`),
  qualityProfiles: () => request<QualityProfile[]>('GET', '/api/quality-profiles'),
  setMonitoring: (
    itemId: number,
    settings: {
      mode?: MonitorMode
      quality_profile_id?: number | null
      wanted_follows?: string | null
    },
  ) => request<void>('PUT', `/api/items/${itemId}/monitoring`, settings),
  apiKeys: () => request<ApiKey[]>('GET', '/api/api-keys'),
  createApiKey: (name: string) => request<NewApiKey>('POST', '/api/api-keys', { name }),
  revokeApiKey: (id: number) => request<void>('DELETE', `/api/api-keys/${id}`),
  webhooks: () => request<Webhook[]>('GET', '/api/webhooks'),
  createWebhook: (input: WebhookInput) => request<NewWebhook>('POST', '/api/webhooks', input),
  updateWebhook: (id: number, input: WebhookInput) =>
    request<Webhook>('PATCH', `/api/webhooks/${id}`, input),
  deleteWebhook: (id: number) => request<void>('DELETE', `/api/webhooks/${id}`),
  testWebhook: (id: number) =>
    request<{ ok: boolean; error?: string | null }>('POST', `/api/webhooks/${id}/test`),
  plugins: () => request<Plugin[]>('GET', '/api/plugins'),
  addPlugin: (name: string) => request<NewPlugin>('POST', '/api/plugins', { name }),
  removePlugin: (id: number) => request<void>('DELETE', `/api/plugins/${id}`),
  renewPluginToken: (id: number) => request<NewPlugin>('POST', `/api/plugins/${id}/token`),
  /** The plugin checks them first; with errors, nothing is saved. */
  setPluginSettings: (id: number, settings: Record<string, unknown>) =>
    request<PluginSettingsSaved>('PUT', `/api/plugins/${id}/settings`, { settings }),
  /** What a plugin can get for an episode or movie. */
  fetcherSearch: (itemId: number, plugin: number) =>
    request<FoundResults>('POST', `/api/items/${itemId}/fetchers/${plugin}/search`),
  /** What a plugin can get for some of a series' episodes. */
  fetcherSearchSeries: (seriesId: number, plugin: number, episodes: number[]) =>
    request<FoundResults>('POST', `/api/series/${seriesId}/fetchers/${plugin}/search`, {
      episodes,
    }),
  /** `episodes` are what to get from a pack. */
  fetcherPick: (
    from: { itemId: number } | { seriesId: number },
    plugin: number,
    resultId: string,
    { episodes = [], replace }: { episodes?: PickedEpisode[]; replace?: boolean } = {},
  ) =>
    request<void>(
      'POST',
      `/api/${'itemId' in from ? `items/${from.itemId}` : `series/${from.seriesId}`}/fetchers/${plugin}/pick`,
      { result_id: resultId, episodes, replace },
    ),
  fetcherCancel: (itemId: number, plugin: number) =>
    request<void>('POST', `/api/items/${itemId}/fetchers/${plugin}/cancel`),
  /** Stops what's left of a season or another pack. */
  fetcherCancelGroup: (plugin: number, group: string) =>
    request<void>('POST', `/api/fetchers/${plugin}/cancel`, { group }),
  /** Goes on with what failed, where the plugin can. */
  fetcherRetry: (itemId: number, plugin: number) =>
    request<void>('POST', `/api/items/${itemId}/fetchers/${plugin}/retry`),
  /** Tries again what failed of a season or another pack. */
  fetcherRetryGroup: (plugin: number, group: string) =>
    request<void>('POST', `/api/fetchers/${plugin}/retry`, { group }),
  organize: (itemId: number, dryRun: boolean) =>
    request<MovePlan>('POST', `/api/items/${itemId}/organize`, { dry_run: dryRun }),
  listImports: (libraryId: number, path: string) =>
    request<ImportListing>('POST', '/api/imports/list', { library_id: libraryId, path }),
  importFile: (file: ImportFile) => request<ImportResult>('POST', '/api/imports/file', file),
  /** Files to import as a series or movie someone chose; nothing is added. */
  planImportAs: (plan: PlanImportAs) => request<ImportGroup>('POST', '/api/imports/plan', plan),
  /** The metadata provider's closest results for a file nothing in the library matched. */
  identifyImport: (libraryId: number, relativePath: string) =>
    request<TitleCandidate[]>('POST', '/api/imports/identify', {
      library_id: libraryId,
      relative_path: relativePath,
    }),
  /**
   * What a file is, once its series or movie is known: a provider's (added to
   * the library first) or one in the library. Episodes are read from the name.
   */
  guessImport: (
    libraryId: number,
    title: { provider_id: string } | { item_id: number },
    relativePath: string,
  ) =>
    request<ImportGuess>('POST', '/api/imports/add', {
      library_id: libraryId,
      relative_path: relativePath,
      ...title,
    }),
  previewOrganize: (scope: OrganizeScope) =>
    request<OrganizePreview>('POST', '/api/organize/preview', scope),
  /** Moves first, then series folders. */
  applyOrganize: (moves: PlannedMove[], folders: FolderRename[] = []) =>
    request<OrganizeApplied>('POST', '/api/organize/apply', { moves, folders }),
  moveSeries: (seriesId: number, rootId: number, dryRun: boolean) =>
    request<MovePlan>('POST', `/api/series/${seriesId}/move`, { root_id: rootId, dry_run: dryRun }),
  fixFolderIds: (seriesId: number, rootId: number) =>
    request<FolderRename>('POST', `/api/series/${seriesId}/fix-folder-ids`, { root_id: rootId }),
  placementExample: (libraryId: number) =>
    request<PlacementExample | null>('GET', `/api/libraries/${libraryId}/placement-example`),

  authStatus: () => request<AuthStatus>('GET', '/api/auth/status'),
  serverInfo: () => request<Schemas['ServerInfo']>('GET', '/api/server-info'),
  setup: (name: string, password: string) =>
    request<User>('POST', '/api/auth/setup', { name, password }),
  login: (name: string, password: string) =>
    request<User>('POST', '/api/auth/login', { name, password }),
  logout: () => request<void>('POST', '/api/auth/logout'),
  /** Signs in as a new guest, when the server lets guests in. */
  guest: () => request<User>('POST', '/api/auth/guest'),
  updateMe: (changes: {
    name?: string
    email?: string
    password?: string
    current_password?: string
    sign_out_devices?: boolean
    incognito?: boolean
  }) => request<User>('PATCH', '/api/me', changes),
  mySignIn: () => request<MySignIn>('GET', '/api/me/sign-in'),
  unlinkMine: (loginId: number) => request<void>('DELETE', `/api/me/logins/${loginId}`),
  myDevices: () => request<Device[]>('GET', '/api/me/devices'),
  signOutDevice: (id: number) => request<void>('DELETE', `/api/me/devices/${id}`),
  signOutDevices: () => request<void>('DELETE', '/api/me/devices'),
  pairingRequest: (code: string) =>
    request<PairingRequest>('GET', `/api/me/pair?${query({ code })}`),
  answerPairing: (code: string, approve: boolean) =>
    request<PairingRequest>('POST', '/api/me/pair', { code, approve }),
  users: () => request<ManagedUser[]>('GET', '/api/users'),
  createUser: (name: string, password: string, role: Role) =>
    request<User>('POST', '/api/users', { name, password, role }),
  updateUser: (
    id: number,
    changes: { name?: string; email?: string; password?: string; role?: Role },
  ) => request<User>('PATCH', `/api/users/${id}`, changes),
  deleteUser: (id: number) => request<void>('DELETE', `/api/users/${id}`),
  /** Invites nobody has used yet, expired ones too. */
  invites: () => request<Invite[]>('GET', '/api/invites'),
  /** The message is shown to whoever opens the link. */
  createInvite: (name: string, message?: string) =>
    request<NewLink>('POST', '/api/invites', { name, message }),
  revokeInvite: (id: number) => request<void>('DELETE', `/api/invites/${id}`),
  /** A link for a user to choose a new password. */
  createPasswordLink: (id: number) => request<NewLink>('POST', `/api/users/${id}/password-link`),
  /** What an invite or password link is for. Doesn't use it up. */
  link: (token: string) => request<LinkInfo>('POST', '/api/auth/link', { token }),
  /** Uses a link up and signs in. */
  acceptLink: (
    token: string,
    password: string,
    options: { name?: string; sign_out_devices?: boolean },
  ) => request<User>('POST', '/api/auth/link/accept', { token, password, ...options }),
  /** Uses an invite by signing in with a provider; go to the URL it returns. */
  startInvite: (key: string, token: string, name: string) =>
    request<Schemas['GoTo']>('POST', `/api/auth/oidc/${encodeURIComponent(key)}/invite`, {
      token,
      name,
    }),
  /** Approve (`active`), decline or turn off (`disabled`), or turn back on. */
  setUserStatus: (id: number, status: UserStatus) =>
    request<User>('PUT', `/api/users/${id}/status`, { status }),
  unlinkUser: (id: number, loginId: number) =>
    request<void>('DELETE', `/api/users/${id}/logins/${loginId}`),

  /** Full-page navigation: the provider's sign-in, then back here. */
  signInWithUrl: (key: string, opts: { link?: boolean; thenConfirm?: boolean } = {}) =>
    `/api/auth/oidc/${encodeURIComponent(key)}/start?${query({
      link: opts.link || undefined,
      then_confirm: opts.thenConfirm || undefined,
    })}`,
  confirmation: () => request<Confirmation>('GET', '/api/auth/oidc/confirm'),
  confirm: (password: string) => request<User>('POST', '/api/auth/oidc/confirm', { password }),
  declineConfirm: () => request<User>('POST', '/api/auth/oidc/confirm/decline'),
  signInSettings: () => request<SignInSettings>('GET', '/api/auth-providers'),
  createProvider: (input: ProviderInput) =>
    request<ProviderView>('POST', '/api/auth-providers', input),
  updateProvider: (key: string, input: ProviderInput) =>
    request<ProviderView>('PUT', `/api/auth-providers/${encodeURIComponent(key)}`, input),
  deleteProvider: (key: string) =>
    request<{ disabled_users: number }>('DELETE', `/api/auth-providers/${encodeURIComponent(key)}`),
  /** Edit a provider from environment variables here instead. */
  overrideProvider: (key: string) =>
    request<ProviderView>('POST', `/api/auth-providers/${encodeURIComponent(key)}/override`),
  /** Go back to the provider's environment variables. */
  revertProvider: (key: string) =>
    request<ProviderView>('DELETE', `/api/auth-providers/${encodeURIComponent(key)}/override`),
  testIssuer: (issuer: string) =>
    request<{ issuer: string }>('POST', '/api/auth-providers/test', { issuer }),
  /** Asks the provider about settings, saved or not, without anyone signing in. */
  checkProvider: (existing: string | null, provider: ProviderInput) =>
    request<CheckReport>('POST', '/api/auth-providers/check', { existing, provider }),
  /** Starts a test sign-in; open the URL in a new window. */
  tryProvider: (existing: string | null, provider: ProviderInput) =>
    request<{ url: string }>('POST', '/api/auth-providers/try', { existing, provider }),
  testReport: (token: string) =>
    request<TestReport>('GET', `/api/auth-providers/tests/${encodeURIComponent(token)}`),
  setPasswordSignIn: (on: boolean) =>
    request<void>('PUT', '/api/auth-settings', { password_sign_in: on }),
  setGuestAccess: (on: boolean) => request<void>('PUT', '/api/auth-settings', { guest_access: on }),

  serverSettings: () => request<ServerSettings>('GET', '/api/server-settings'),
  updateServerSettings: (changes: ServerSettingsChanges) =>
    request<void>('PUT', '/api/server-settings', changes),
  motd: () => request<Schemas['MotdView']>('GET', '/api/motd'),
  updates: () => request<UpdatesView>('GET', '/api/updates'),
  transcoding: () => request<Transcoding>('GET', '/api/transcoding'),
  updateTranscoding: (changes: TranscodingChanges) =>
    request<Transcoding>('PUT', '/api/transcoding', changes),
  checkUpdates: () => request<UpdatesView>('POST', '/api/updates/check'),
  installUpdate: () => request<void>('POST', '/api/updates/install'),

  versions: (itemId: number) => request<Version[]>('GET', `/api/items/${itemId}/versions`),
  /** Starts a playback session, ending the one this browser had. */
  play: (itemId: number, choice: PlayChoice, caps: ClientCaps, startSeconds?: number) =>
    request<PlayPlan>('POST', `/api/items/${itemId}/play`, {
      ...choice,
      caps,
      start_seconds: startSeconds,
    }),
  /** Changes how a session plays: version, quality, audio, or where it starts. */
  replan: (sessionId: string, choice: PlayChoice, caps: ClientCaps, startSeconds?: number) =>
    request<PlayPlan>('PUT', `/api/sessions/${sessionId}/plan`, {
      ...choice,
      caps,
      start_seconds: startSeconds,
    }),
  /** Remembers the audio and subtitles picked, for the title or its library. */
  saveTracks: (sessionId: string, picked: PickedTracks) =>
    request<void>('PUT', `/api/sessions/${sessionId}/tracks`, picked),
  /** Remembers how much later or earlier a file's subtitles are shown; also when closing. */
  saveSubtitleDelay: (delay: components['schemas']['SubtitleDelay']) =>
    request<void>('PUT', '/api/me/subtitle-delay', delay, { keepalive: true }),
  streamStats: (sessionId: string) => request<StreamStats>('GET', `/api/sessions/${sessionId}`),
  /** Keeps going when the page is closing, so the session ends. */
  stopPlay: (sessionId: string) =>
    request<void>('DELETE', `/api/sessions/${sessionId}`, undefined, { keepalive: true }),
  /** Keeps going when the page is closing, so the last position is saved. */
  progress: (sessionId: string, position: number, duration?: number | null, state?: PlayerState) =>
    request<ItemWatch>(
      'PUT',
      `/api/sessions/${sessionId}/progress`,
      { position_seconds: position, duration_seconds: duration ?? undefined, state },
      { keepalive: true },
    ),
  /** Tells an admin something's wrong with a movie or episode. */
  reportProblem: (itemId: number, report: NewReport) =>
    request<Problem>('POST', `/api/items/${itemId}/flags`, report),
  /** Movies and shows at the metadata provider that can be asked for. */
  requestableTitles: (q: string, library?: Library) => {
    const query = new URLSearchParams({ q })
    if (library) {
      query.set('kind', library.kind === 'movies' ? 'movie' : 'series')
      query.set('library_id', String(library.id))
    }
    return request<RequestableTitle[]>('GET', `/api/me/requests/titles?${query}`)
  },
  requestableSeasons: (providerId: string) =>
    request<Schemas['RequestableSeason'][]>(
      'GET',
      `/api/me/requests/titles/${encodeURIComponent(providerId)}/seasons`,
    ),
  /** Everyone's requests. */
  requests: () => request<TitleRequest[]>('GET', '/api/requests'),
  requestThread: (id: number) => request<RequestThread>('GET', `/api/requests/${id}`),
  requestTitle: (body: Schemas['NewRequest']) =>
    request<TitleRequest>('POST', '/api/me/requests', body),
  voteForRequest: (id: number) => request<TitleRequest>('PUT', `/api/requests/${id}/vote`),
  /** Takes back a vote, or one's own request. */
  withdrawRequest: (id: number) => request<void>('DELETE', `/api/requests/${id}/vote`),
  commentOnRequest: (id: number, text: string) =>
    request<RequestThread>('POST', `/api/requests/${id}/comments`, { text }),
  deleteRequestComment: (id: number, comment: number) =>
    request<void>('DELETE', `/api/requests/${id}/comments/${comment}`),
  /** Admins only. */
  /** Adds a show or movie without files. */
  addTitle: (kind: RequestableTitle['kind'], body: Schemas['AddItem']) =>
    request<ImportReport>('POST', kind === 'movie' ? '/api/movies' : '/api/series', body),
  decideRequest: (id: number, decision: Schemas['DecideRequest']) =>
    request<TitleRequest>('PUT', `/api/requests/${id}`, decision),
  /** What you've sent to the developers of Media Cabinet. */
  myFeedback: () => request<FeedbackThread[]>('GET', '/api/me/feedback'),
  sendFeedback: (feedback: NewFeedback) =>
    request<FeedbackConversation>('POST', '/api/me/feedback', feedback),
  feedbackThread: (id: number) => request<FeedbackConversation>('GET', `/api/me/feedback/${id}`),
  replyToFeedback: (id: number, message: string) =>
    request<FeedbackConversation>('POST', `/api/me/feedback/${id}/replies`, { message }),
  feedbackSeen: (id: number) => request<void>('PUT', `/api/me/feedback/${id}/seen`),
  refreshFeedback: () => request<void>('POST', '/api/me/feedback/refresh'),
  /** Admins only. */
  flags: (state: FlagState = 'open') => request<FlaggedItem[]>('GET', `/api/flags?state=${state}`),
  closeFlag: (id: number, state: 'resolved' | 'dismissed', note?: string) =>
    request<void>('PUT', `/api/flags/${id}`, { state, note: note || undefined }),
  /** An episode or movie; for a series, all its episodes or just `episodes`. */
  setPlayed: (itemId: number, played: boolean, episodes?: number[]) =>
    request<{ changed: number }>('PUT', `/api/items/${itemId}/played`, { played, episodes }),

  /** What happened, newest first, as far as the signed-in user may see. */
  activity: (q: ActivityQuery = {}) => request<ActivityPage>('GET', `/api/activity?${query(q)}`),
  clearMyWatchActivity: () => request<{ removed: number }>('DELETE', '/api/activity/mine/watch'),
  /** How much everyone watched in the last `days`. Admins only. */
  watchStats: (days: number) => request<WatchStats>('GET', `/api/activity/stats?days=${days}`),
  /** What's being played right now, as far as the signed-in user may see. */
  nowPlaying: () => request<NowPlaying>('GET', '/api/activity/now'),
  /** The server's load over the last hour; only samples after `since` when given. Admins only. */
  monitor: (since?: number) =>
    request<MonitorPage>('GET', `/api/monitor${since ? `?since=${since}` : ''}`),

  playlists: (seriesId?: number) =>
    request<Playlist[]>('GET', `/api/playlists${seriesId ? `?series_id=${seriesId}` : ''}`),
  createPlaylist: (input: PlaylistInput) => request<Playlist>('POST', '/api/playlists', input),
  updatePlaylist: (id: number, input: PlaylistInput) =>
    request<Playlist>('PATCH', `/api/playlists/${id}`, input),
  deletePlaylist: (id: number) => request<void>('DELETE', `/api/playlists/${id}`),
}
