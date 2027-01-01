import { useLibraryList } from '../api/shared'
import { useRef, useState } from 'react'
import { api, artworkUrl, type LinkedFile } from '../api/client'
import { useApi } from '../api/useApi'
import { Badge } from '../components/Badge'
import { EditDetails } from '../components/EditDetails'
import { FailureText, RetryItemButton } from '../components/Retry'
import { ChevronDownIcon, PencilIcon, PlayIcon, PlusIcon } from '../components/Icons'
import { LibraryBack } from '../components/LibraryBack'
import { Link } from '../components/Link'
import { CastSection } from '../components/People'
import { Failed, Loading } from '../components/Status'
import { airDate, bytes, resolution, runtime, seriesTone } from '../lib/format'
import { crewNames } from '../lib/people'
import { FindButton } from '../components/Find'
import { ProblemNotice, ReportButton } from '../components/ReportProblem'
import { useCanFind } from '../lib/fetchers'
import { useLiveEvents } from '../lib/live'
import { useMode } from '../lib/prefs'
import { itemPath, useCanonicalPath } from '../lib/router'
import { useUser } from '../lib/session'
import { liveAcquisition, unavailableBadge } from '../lib/wording'
import { DetailArtwork, DetailHeader, MetaLine } from './detail/DetailHeader'
import detail from './detail/Detail.module.css'
import { LOCKABLE, facts, lockedLabel, matchedTo } from './detail/metadata'
import { ranked, versionName } from './detail/files'
import { Versions } from './detail/Versions'
import styles from './MoviePage.module.css'

const SHORT_HDR: Record<string, string> = { dolby_vision: 'DV', hdr10: 'HDR10', hlg: 'HLG' }

/** `4K DV`, for the Play button. */
function shortName(f: LinkedFile) {
  const height = resolution(f.height, f.width)
  return (
    [height === '2160p' ? '4K' : height, f.hdr_format ? SHORT_HDR[f.hdr_format] : null]
      .filter(Boolean)
      .join(' ') || 'Version'
  )
}

/** A movie, or with `folderVideo` a video of a folder library, which has no metadata. */
export function MoviePage({ id, folderVideo = false }: { id: number; folderVideo?: boolean }) {
  const [mode] = useMode()
  const movie = useApi(`movie:${id}`, () => api.movieDetail(id))
  const about = useApi(`about:${id}`, () => api.about(id))
  const versions = useApi(`versions:${id}`, () => api.versions(id))
  const reloadFiles = () => Promise.all([movie.reload(), versions.reload()])
  const libraries = useLibraryList()
  useCanonicalPath(movie.data ? itemPath(id, movie.data.library_id) : null)
  const admin = useUser().role === 'admin'
  // Without a file, getting one is what there is to do, also outside Edit mode.
  const canFind = useCanFind(
    admin && !folderVideo && (mode === 'manage' || movie.data?.presence === 'absent'),
  )
  useLiveEvents(
    [
      'acquisition.changed',
      'file.added',
      'file.missing',
      'file.restored',
      'flag.created',
      'flag.reported',
      'flag.resolved',
      'flag.dismissed',
      'file.removed',
      'link.created',
      'link.changed',
      'link.removed',
    ],
    () => reloadFiles(),
  )
  const [editing, setEditing] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  /** The version picked here; until then the server's first choice plays. */
  const [picked, setPicked] = useState<number | null>(null)
  const [menuOpen, setMenuOpen] = useState(false)
  const menu = useRef<HTMLDivElement>(null)
  if (movie.error) {
    return <Failed error={movie.error} onRetry={movie.reload} />
  }
  if (!movie.data) {
    return <Loading />
  }
  const m = movie.data
  const manage = mode === 'manage'
  const tone = seriesTone(m.title)
  const poster = artworkUrl(m, 'poster')
  const frame = artworkUrl(m, 'thumbnail')
  const present = m.files.filter((f) => f.status === 'present')
  const folder = m.files[0]?.relative_path.split('/').slice(0, -1).join('/') ?? ''
  const locked = m.locked_fields.length > 0
  const live = liveAcquisition(m)
  const retryButton = admin && (
    <RetryItemButton
      itemId={id}
      report={live}
      title={m.title}
      className={detail.secondary}
      onError={setNotice}
    />
  )
  const played = m.watch?.played ?? false
  const resuming = (m.watch?.position_seconds ?? 0) > 0 && !played

  const serverChoice = versions.data?.[0]?.file_id ?? present[0]?.file_id
  const selectedId = present.some((f) => f.file_id === picked) ? picked : serverChoice
  const selected = present.find((f) => f.file_id === selectedId)
  const multiple = present.length > 1
  const playLink =
    picked != null && selectedId === picked ? `/play/${m.id}?file=${picked}` : `/play/${m.id}`
  const files = ranked(m.files, versions.data)

  const run = async (label: string, action: () => Promise<unknown>) => {
    setNotice(`${label}…`)
    try {
      await action()
      setNotice(`${label} done.`)
      await Promise.all([movie.reload(), about.reload()])
    } catch (e) {
      setNotice(`${label} failed: ${(e as Error).message}`)
    }
  }

  const viewerFacts = folderVideo
    ? facts(
        { label: 'File', value: present[0] && resolution(present[0].height, present[0].width) },
        { label: 'Size', value: present[0] && bytes(present[0].size) },
      )
    : facts(
        { label: 'Director', value: crewNames(about.data, ['Director']) },
        { label: 'Writer', value: crewNames(about.data, ['Screenplay', 'Writer']) },
        { label: 'Studio', value: about.data?.studios[0] },
        {
          label: 'Released',
          value: m.released_at != null ? airDate(m.released_at, false) : m.year,
        },
      )
  const location = m.files[0]
  const editorFacts = facts(
    { label: 'Matched to', value: !folderVideo && matchedTo(m.external_ids) },
    { label: 'Library', value: libraries.data?.find((l) => l.id === m.library_id)?.name },
    {
      label: 'Path',
      value: location && [location.root_path.replace(/\/$/, ''), folder].filter(Boolean).join('/'),
    },
    { label: 'Locked fields', value: !folderVideo && lockedLabel(m.locked_fields) },
  )

  return (
    <DetailHeader
      titleId="movie-title"
      backdrop={artworkUrl(m, 'backdrop') ?? frame}
      tone={tone}
      wide={!poster && Boolean(frame)}
      back={
        <LibraryBack
          libraryId={m.library_id}
          folder={folderVideo ? folder : undefined}
          className={detail.back}
        />
      }
      barActions={
        manage &&
        !folderVideo && (
          <>
            <button
              type="button"
              className={detail.barButton}
              onClick={() => run('Refresh', () => api.refreshItem(id))}
            >
              Refresh metadata
            </button>
            <button
              type="button"
              className={detail.barButton}
              disabled
              title="Changing a movie's match isn't built yet"
            >
              Fix match
            </button>
          </>
        )
      }
      artwork={
        <DetailArtwork
          src={poster ?? frame}
          tone={tone}
          wide={!poster && Boolean(frame)}
          label={m.title}
          editing={manage}
        >
          {manage && (
            <button
              type="button"
              className={detail.changeArt}
              disabled
              title="Changing artwork isn't built yet"
            >
              Change artwork
            </button>
          )}
        </DetailArtwork>
      }
      facts={manage ? editorFacts : viewerFacts}
      below={
        <>
          {manage && editing && (
            <EditDetails
              itemId={id}
              title={m.title}
              year={m.year}
              overview={m.overview}
              onSaved={() => {
                setEditing(false)
                movie.reload()
              }}
              onCancel={() => setEditing(false)}
            />
          )}
          {!manage && !folderVideo && <CastSection about={about.data} />}
        </>
      }
    >
      <div className={detail.titleRow}>
        <h1 id="movie-title" className={detail.title}>
          {m.title}
        </h1>
        {manage && (
          <button
            type="button"
            className={`${detail.round} ${detail.small}`}
            aria-label="Edit title"
            onClick={() => setEditing(true)}
          >
            <PencilIcon />
          </button>
        )}
      </div>
      <MetaLine parts={[m.year, m.genres[0], runtime(m.runtime_seconds)]} about={about.data} />
      {about.data?.tagline && <p className={detail.tagline}>{about.data.tagline}</p>}
      {m.overview && <p className={detail.overview}>{m.overview}</p>}

      {manage ? (
        <div className={detail.actions}>
          <button type="button" className={detail.primary} onClick={() => setEditing(!editing)}>
            Edit metadata
          </button>
          {!folderVideo && (
            <button
              type="button"
              className={detail.secondary}
              onClick={() =>
                run(locked ? 'Unlock' : 'Lock', () => api.setLocks(id, locked ? [] : LOCKABLE))
              }
            >
              {locked ? 'Unlock fields' : 'Lock fields'}
            </button>
          )}
          {canFind && <FindButton itemId={id} title={m.title} className={detail.secondary} />}
          {retryButton}
          {m.presence === 'absent' && live && <Badge badge={unavailableBadge(m)} />}
        </div>
      ) : (
        <div className={detail.actions}>
          {present.length > 0 ? (
            <>
              <div
                ref={menu}
                className={styles.split}
                onBlur={(e) => {
                  if (!menu.current?.contains(e.relatedTarget)) {
                    setMenuOpen(false)
                  }
                }}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') {
                    setMenuOpen(false)
                  }
                }}
              >
                <Link to={playLink} className={styles.splitPlay}>
                  <PlayIcon />
                  {resuming ? 'Resume' : 'Play'}
                </Link>
                {multiple && selected && (
                  <button
                    type="button"
                    className={styles.splitCaret}
                    aria-label={`Choose version, currently ${versionName(selected)}`}
                    aria-haspopup="menu"
                    aria-expanded={menuOpen}
                    onClick={() => setMenuOpen(!menuOpen)}
                  >
                    {shortName(selected)}
                    <ChevronDownIcon />
                  </button>
                )}
                {multiple && menuOpen && (
                  <div role="menu" aria-label="Versions" className={styles.menu}>
                    {present.map((f) => (
                      <button
                        key={f.file_id}
                        type="button"
                        role="menuitemradio"
                        aria-checked={f.file_id === selectedId}
                        className={styles.menuItem}
                        onClick={() => {
                          setPicked(f.file_id)
                          setMenuOpen(false)
                        }}
                      >
                        <span>{versionName(f)}</span>
                        <span className={styles.size}>{bytes(f.size)}</span>
                      </button>
                    ))}
                  </div>
                )}
              </div>
              <button
                type="button"
                className={detail.secondary}
                onClick={() =>
                  api
                    .setPlayed(m.id, !played)
                    .then(movie.reload, (e: Error) =>
                      setNotice(`Couldn't change watched state: ${e.message}`),
                    )
                }
              >
                {played ? 'Mark unwatched' : 'Mark watched'}
              </button>
              <ReportButton
                itemId={m.id}
                title={m.title}
                className={detail.secondary}
                onSent={movie.reload}
              />
            </>
          ) : (
            <>
              {canFind && <FindButton itemId={id} title={m.title} className={detail.primary} />}
              {m.presence === 'absent' && retryButton}
              <Badge badge={unavailableBadge(m)} />
            </>
          )}
          {!folderVideo && (
            <button
              type="button"
              className={detail.round}
              aria-label="Add to collection"
              disabled
              title="Collections aren't built yet"
            >
              <PlusIcon />
            </button>
          )}
        </div>
      )}
      {admin && (manage || m.presence === 'absent') && <FailureText report={live} />}
      {m.problem && <ProblemNotice problem={m.problem} />}
      {notice && (
        <p className={detail.notice} role="status">
          {notice}
        </p>
      )}
      {manage && m.refresh_error && (
        <p className={detail.notice}>Last refresh failed: {m.refresh_error}</p>
      )}

      <Versions
        itemId={m.id}
        files={files}
        versions={versions.data}
        selectedId={selectedId}
        manage={manage}
        folderVideo={folderVideo}
        onSelect={setPicked}
        onChanged={reloadFiles}
      />
    </DetailHeader>
  )
}
