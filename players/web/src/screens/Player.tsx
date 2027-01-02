import { useCallback, useEffect, useMemo, useRef, useState } from 'preact/hooks'
import { rememberedQuality, rememberFailures, rememberQuality } from '@core/caps'
import { chapterAt, chapterName, nextChapter, previousChapter } from '@core/chapters'
import { episodeLine } from '@core/episode'
import { clock, resolution } from '@core/labels'
import { PlaybackSession } from '@core/session'
import { startPlaying } from '@core/stream'
import { parseVtt, textAt, type Cue } from '@core/subtitles'
import { audioLabel, qualityLabel, subtitlesLabel } from '@core/trackLabels'
import { NO_SUBTITLES, subtitleUrl, type PlayChoice } from '@core/tracks'
import { previewFrame, sheetUrls } from '@core/trickplay'
import type { Screen } from '../App'
import {
  api,
  artworkUrl,
  authorization,
  mediaToken,
  mediaUrl,
  session as signIn,
  sessionApi,
  type Version,
} from '../api'
import { focusOn, useBack, useInitialFocus, useKeys, usePointerMove, useRemote } from '../focus'
import { loadHls } from '../hls'
import {
  AlertIcon,
  AudioIcon,
  BackIcon,
  CaptionsIcon,
  ChevronUpIcon,
  NextChapterIcon,
  NextEpisodeIcon,
  PauseIcon,
  PlayFilledIcon,
  PreviousChapterIcon,
  SkipIcon,
  Spinner,
} from '../icons'
import { platform, type RemoteAction } from '../platform'
import { pickArtwork } from './Card'
import { DELAY_STEP_MS, MODES, PlayerMenu, type Menu } from './PlayerMenu'

const SEEK_STEP = 10
/** The remote's fast-forward and rewind buttons go further. */
const REMOTE_SEEK_STEP = 30
const CONTROLS_HIDE_MS = 4000
/** A seek left waiting this long plays from there, so nobody is left stuck in it. */
const SEEK_COMMIT_MS = 5000
/** How long before the end the next episode is offered. */
const UP_NEXT_SECONDS = 30
/** How long after the end the next episode starts by itself. */
const COUNTDOWN_SECONDS = 10

/** TVs have less memory to spare than computers. */
const HLS_LIMITS = { maxBufferLength: 30, maxMaxBufferLength: 60, backBufferLength: 30 }

/**
 * What's over the video. `timeline` is feedback, such as after the remote's
 * play button, and `seeking` moves a target that plays once confirmed. Neither
 * has buttons, so left and right keep seeking: only `controls` lets them move focus.
 */
type Overlay = 'hidden' | 'timeline' | 'seeking' | 'controls'

/** How often the media token is checked, well within the hour it's renewed ahead. */
const TOKEN_CHECK_MS = 20 * 60 * 1000

/** What keys go to, from an error down. */
type Layer = Overlay | 'menu' | 'upNext' | 'loading' | 'error'

const capitalise = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)

/** The quality chip's text, short to fit beside the others: `1080p`, or the preset's height. */
function qualityChip(plan: NonNullable<PlaybackSession['plan']>): string {
  if (plan.quality !== 'original') {
    return qualityLabel(plan).split(' · ')[0]
  }
  return resolution(plan.version.height, plan.version.width) ?? 'Original'
}

/** How often subtitles are checked: `timeupdate` comes only every 250 ms or so. */
const SUBTITLE_CHECK_MS = 100

/** Draws subtitles over the video, whose time is the cues' moved by `shift` seconds. */
function Subtitles({
  video,
  url,
  shift,
  raised,
}: {
  video: HTMLVideoElement
  url: string
  shift: number
  raised: boolean
}) {
  const [cues, setCues] = useState<Cue[]>([])
  const [text, setText] = useState('')

  useEffect(() => {
    let current = true
    setCues([])
    setText('')
    api.subtitles(url).then(
      (vtt) => {
        if (current) {
          setCues(parseVtt(vtt))
        }
      },
      () => {
        if (current) {
          setText("These subtitles couldn't be loaded.")
        }
      },
    )
    return () => {
      current = false
    }
  }, [url])

  useEffect(() => {
    if (cues.length === 0) {
      return
    }
    const update = () => setText(textAt(cues, video.currentTime - shift))
    update()
    const timer = window.setInterval(update, SUBTITLE_CHECK_MS)
    video.addEventListener('seeked', update)
    return () => {
      window.clearInterval(timer)
      video.removeEventListener('seeked', update)
    }
  }, [video, cues, shift])

  return text ? <p className={raised ? 'subtitles raised' : 'subtitles'}>{text}</p> : null
}

/** Plays an item, with controls drawn here because streams can start partway in. */
export function Player({
  screen,
  onLeave,
  onReplace,
}: {
  screen: { itemId: number; title: string }
  onLeave: () => void
  onReplace: (screen: Screen) => void
}) {
  const [video, setVideo] = useState<HTMLVideoElement | null>(null)
  const [token, setToken] = useState<string | null>(null)
  const [versions, setVersions] = useState<Version[] | null>(null)
  const [, setTick] = useState(0)
  const [overlay, setOverlay] = useState<Overlay>('hidden')
  const [menu, setMenu] = useState<Menu | null>(null)
  /** Where a seek by the remote is headed, until it's confirmed or turned down. */
  const [seekAt, setSeekAt] = useState<number | null>(null)
  /** The video has shown a frame, so what's loading after that is a pause, not a start. */
  const [started, setStarted] = useState(false)
  const [ended, setEnded] = useState(false)
  const [dismissed, setDismissed] = useState(false)
  const [countdown, setCountdown] = useState(COUNTDOWN_SECONDS)
  const [backdropFailed, setBackdropFailed] = useState(false)
  const hideTimerRef = useRef<number | undefined>(undefined)
  const commitTimerRef = useRef<number | undefined>(undefined)
  const seekAtRef = useRef<number | null>(null)
  const menuRef = useRef<Menu | null>(null)
  useEffect(() => {
    menuRef.current = menu
  }, [menu])
  /** The chip whose list was open last, for focus to go back to. */
  const lastMenuRef = useRef<Menu | null>(null)
  const listRef = useRef<HTMLDivElement>(null)
  const timelineRef = useRef<HTMLDivElement>(null)
  /** The timeline's width, measured when seeking starts, to place the preview. */
  const [timelineWidth, setTimelineWidth] = useState(0)
  const redraw = useCallback(() => setTick((n) => n + 1), [])

  /** Fades what's showing after a while, unless it's wanted: paused, seeking or choosing. */
  const hideLater = useCallback(() => {
    window.clearTimeout(hideTimerRef.current)
    hideTimerRef.current = window.setTimeout(() => {
      setOverlay((now) => (now === 'seeking' || menuRef.current || video?.paused ? now : 'hidden'))
    }, CONTROLS_HIDE_MS)
  }, [video])

  const show = useCallback(
    (next: Overlay) => {
      setOverlay(next)
      hideLater()
    },
    [hideLater],
  )

  // A long film can outlast the token, which every range request sends. The next
  // stream (or a retry, when the old one is refused) uses the newest.
  const tokenRef = useRef('')
  useEffect(() => {
    const renew = () =>
      mediaToken().then((fresh) => {
        tokenRef.current = fresh
        return fresh
      })
    const timer = window.setInterval(() => renew().catch(() => undefined), TOKEN_CHECK_MS)
    renew().then(setToken, (err: Error) => window.showCrash(err.message))
    return () => window.clearInterval(timer)
  }, [screen.itemId])

  useEffect(() => {
    api.versions(screen.itemId).then(setVersions, () => undefined)
  }, [screen.itemId])

  const playback = useMemo(() => {
    if (!video || !token) {
      return null
    }
    return new PlaybackSession({
      video,
      itemId: screen.itemId,
      api: sessionApi,
      caps: platform.caps(),
      remember: rememberFailures,
      qualityLimit: rememberedQuality(),
      rememberQuality,
      onChange: redraw,
      loadHls,
      hlsConfig: {
        ...HLS_LIMITS,
        xhrSetup: (xhr) => {
          const auth = authorization()
          if (auth) {
            xhr.setRequestHeader('Authorization', auth)
          }
        },
      },
      fileUrl: (url) => mediaUrl(url, tokenRef.current),
      playlistUrl: (url) => `${signIn.server()}${url}`,
    })
  }, [video, token, screen.itemId, redraw])

  useEffect(() => {
    if (!playback) {
      return
    }
    playback.start()
    return () => playback.destroy()
  }, [playback])

  useEffect(() => {
    const ticking = window.setInterval(redraw, 1000)
    return () => {
      window.clearInterval(ticking)
      window.clearTimeout(hideTimerRef.current)
      window.clearTimeout(commitTimerRef.current)
    }
  }, [redraw])

  const plan = playback?.plan
  const context = plan?.context
  const next = context?.next ?? null
  const isEpisode = context?.kind === 'episode'
  const title = context?.series_title ?? context?.title ?? screen.title
  const position = playback ? playback.position() : 0
  const duration = playback ? playback.duration() : 0
  /** Where the timeline and times point: the seek's target while there is one. */
  const shown = seekAt ?? position
  const fraction = (seconds: number) => (duration > 0 ? Math.min(1, seconds / duration) : 0)
  const chapters = plan?.version.chapters ?? []
  const chapter = chapterAt(chapters, shown)
  const trickplay = plan?.version.trickplay ?? null
  // The sheets load ahead, so the frames are there when seeking starts. The
  // plan, and so this, only changes with a new stream.
  useEffect(() => {
    if (!trickplay || !token) {
      return
    }
    for (const url of sheetUrls(trickplay)) {
      new Image().src = mediaUrl(url, token)
    }
  }, [trickplay, token])

  const nearEnd = duration > 0 && position > 0 && duration - position <= UP_NEXT_SECONDS
  const upNext = next && !dismissed && (ended || nearEnd) ? next : null
  let layer: Layer = menu ? 'menu' : overlay
  if (playback?.error) {
    layer = 'error'
  } else if (!started) {
    layer = 'loading'
  } else if (upNext) {
    layer = 'upNext'
  }
  const seeks = layer === 'hidden' || layer === 'timeline' || layer === 'seeking'
  useInitialFocus(layer)

  // A list takes focus when it opens, and gives it back to its chip when it closes.
  const lastLayerRef = useRef<Layer>(layer)
  useEffect(() => {
    const was = lastLayerRef.current
    lastLayerRef.current = layer
    if (layer === 'menu') {
      const list = listRef.current
      focusOn(list?.querySelector('[data-first]') ?? list?.querySelector('button'))
    } else if (was === 'menu' && layer === 'controls') {
      focusOn(document.querySelector(`[data-key="chip-${lastMenuRef.current}"]`))
    }
  }, [layer])

  const playNext = useCallback(() => {
    if (next) {
      onReplace({
        name: 'player',
        itemId: next.item_id,
        title: context?.series_title ?? next.title,
      })
    }
  }, [next, context?.series_title, onReplace])

  // Once it's over: on to the next episode, or back if there's none or it's been turned down.
  useEffect(() => {
    if (!ended) {
      return
    }
    if (!upNext) {
      onLeave()
    } else if (countdown <= 0) {
      playNext()
    } else {
      const timer = window.setTimeout(() => setCountdown((n) => n - 1), 1000)
      return () => window.clearTimeout(timer)
    }
  }, [ended, upNext, countdown, onLeave, playNext])

  /** It's not over after all: no next episode until it ends again. */
  const goOn = () => {
    setEnded(false)
    setCountdown(COUNTDOWN_SECONDS)
  }

  const placeSeek = useCallback((to: number | null) => {
    seekAtRef.current = to
    setSeekAt(to)
    window.clearTimeout(commitTimerRef.current)
  }, [])

  /** Plays from where the seek got to. */
  const commitSeek = useCallback(() => {
    const to = seekAtRef.current
    placeSeek(null)
    if (playback && to !== null) {
      playback.seekTo(to)
    }
    show('timeline')
  }, [playback, placeSeek, show])

  /** Moves the seek's target, starting one from where playback is. */
  const moveSeek = useCallback(
    (by: number) => {
      if (!playback) {
        return
      }
      const from = seekAtRef.current ?? playback.position()
      const end = playback.duration() || from + by
      placeSeek(Math.min(Math.max(from + by, 0), end))
      setTimelineWidth(timelineRef.current?.offsetWidth ?? 0)
      commitTimerRef.current = window.setTimeout(commitSeek, SEEK_COMMIT_MS)
      setOverlay('seeking')
    },
    [playback, placeSeek, commitSeek],
  )

  const cancelSeek = useCallback(() => {
    placeSeek(null)
    setOverlay('hidden')
  }, [placeSeek])

  const closeMenu = useCallback(() => {
    setMenu(null)
    hideLater()
  }, [hideLater])

  const onKey = useCallback(
    (keyCode: number) => {
      if (!playback) {
        return false
      }
      if (layer === 'menu') {
        // Up and down stay in the list; left and right only move the offset.
        if (keyCode === 38 || keyCode === 40) {
          const buttons: HTMLElement[] = Array.prototype.slice.call(
            listRef.current?.querySelectorAll('button') ?? [],
          )
          const at = buttons.indexOf(document.activeElement as HTMLElement)
          focusOn(buttons[at + (keyCode === 38 ? -1 : 1)])
        } else if (
          (keyCode === 37 || keyCode === 39) &&
          document.activeElement?.hasAttribute('data-adjust')
        ) {
          const by = keyCode === 37 ? -DELAY_STEP_MS : DELAY_STEP_MS
          playback.delaySubtitles(playback.subtitleDelay() + by)
        }
        return keyCode >= 37 && keyCode <= 40
      }
      if (layer === 'controls') {
        hideLater()
        return false
      }
      if (!seeks) {
        return false
      }
      switch (keyCode) {
        case 37:
          moveSeek(-SEEK_STEP)
          return true
        case 39:
          moveSeek(SEEK_STEP)
          return true
        case 13:
          if (layer === 'seeking') {
            commitSeek()
          } else {
            show('controls')
          }
          return true
        case 38:
        case 40:
          if (layer !== 'seeking') {
            show('controls')
          }
          return true
        default:
          return false
      }
    },
    [playback, layer, seeks, hideLater, show, moveSeek, commitSeek],
  )
  useKeys(onKey, seeks || layer === 'menu')

  const onBack = useCallback(() => {
    if (layer === 'upNext' && !ended) {
      setDismissed(true)
      return true
    }
    if (layer === 'menu') {
      closeMenu()
      return true
    }
    if (layer === 'seeking') {
      cancelSeek()
      return true
    }
    if (layer === 'controls' || layer === 'timeline') {
      setOverlay('hidden')
      return true
    }
    return false
  }, [layer, ended, closeMenu, cancelSeek])
  useBack(onBack)

  // A pointer can't ask for the controls with a key, so moving it brings them up.
  const onPointerMove = useCallback(() => {
    if (layer === 'hidden' || layer === 'timeline') {
      show('controls')
    } else if (layer === 'controls') {
      hideLater()
    }
  }, [layer, show, hideLater])
  usePointerMove(onPointerMove)

  /** A click on the picture puts away whatever's over it. */
  const onVideoClick = () => {
    if (layer === 'menu' || layer === 'seeking' || layer === 'controls' || layer === 'timeline') {
      onBack()
    }
  }

  const seekToClick = (event: MouseEvent) => {
    const bar = (event.currentTarget as HTMLElement).getBoundingClientRect()
    if (playback && duration > 0 && layer === 'controls') {
      playback.seekTo(((event.clientX - bar.left) / bar.width) * duration)
      hideLater()
    }
  }

  const onRemote = useCallback(
    (action: RemoteAction) => {
      if (!playback || action === 'back') {
        return
      }
      if (layer === 'hidden' || layer === 'timeline') {
        show('timeline')
      } else if (layer !== 'seeking') {
        hideLater()
      }
      switch (action) {
        case 'playPause':
        case 'play':
          if (layer === 'seeking') {
            commitSeek()
            if (video?.paused) {
              playback.togglePause()
            }
          } else if (action === 'playPause' || video?.paused) {
            playback.togglePause()
          }
          break
        case 'pause':
          if (video && !video.paused) {
            playback.togglePause()
          }
          break
        case 'stop':
          onLeave()
          break
        case 'forward':
        case 'rewind': {
          const by = action === 'forward' ? REMOTE_SEEK_STEP : -REMOTE_SEEK_STEP
          if (seeks) {
            moveSeek(by)
          } else {
            playback.seekBy(by)
          }
          break
        }
        default:
      }
    },
    [playback, video, layer, seeks, show, hideLater, onLeave, moveSeek, commitSeek],
  )
  useRemote(onRemote)

  const openMenu = (which: Menu) => {
    lastMenuRef.current = which
    setMenu(which)
  }

  const choose = (choice: PlayChoice) => {
    playback?.choose(choice)
    closeMenu()
  }

  const toChapter = (target: number | null) => {
    if (playback && target !== null) {
      playback.seekTo(target)
      hideLater()
    }
  }

  const subtitles = plan && playback ? subtitleUrl(plan, playback.choice) : null
  const showsButtons = layer === 'controls' || layer === 'menu'
  const showsBar = showsButtons || layer === 'timeline' || layer === 'seeking'
  const backdrop =
    context && token && !backdropFailed
      ? artworkUrl(context.series_id ?? context.item_id, 'backdrop', token)
      : null

  return (
    <main className="player">
      <video
        ref={setVideo}
        onClick={onVideoClick}
        onLoadedData={() => setStarted(true)}
        onError={() => playback?.videoFailed()}
        onPlay={goOn}
        onSeeking={() => {
          // To somewhere before the end: plays from there. At the very end,
          // playing would start over from the beginning.
          if (ended && video && !video.ended) {
            goOn()
            startPlaying(video)
          }
        }}
        onEnded={() => {
          playback?.report()
          setEnded(true)
        }}
      />
      {video && subtitles && (
        <Subtitles
          video={video}
          url={subtitles}
          shift={playback?.subtitleShift() ?? 0}
          raised={showsBar && layer !== 'timeline' && layer !== 'seeking'}
        />
      )}
      {showsButtons && (
        <header className="player-header">
          <button className="round" data-key="leave" aria-label="Back" onClick={onLeave}>
            <BackIcon />
          </button>
          <div>
            <h1>{title}</h1>
            {isEpisode && context && <p>{episodeLine(context)}</p>}
          </div>
        </header>
      )}
      <div className={showsBar ? 'controls' : 'controls hidden'}>
        <div className="timeline-target" onClick={seekToClick} ref={timelineRef}>
          {layer === 'seeking' && seekAt !== null && (
            <Preview
              frame={trickplay && token ? previewFrame(trickplay, seekAt) : null}
              token={token}
              time={clock(seekAt)}
              chapter={chapter >= 0 ? chapterName(chapters, chapter) : null}
              fraction={fraction(seekAt)}
              width={timelineWidth}
            />
          )}
          <div className={seekAt === null ? 'timeline' : 'timeline seeking'}>
            <div className="timeline-played" style={{ width: `${fraction(position) * 100}%` }} />
            {seekAt !== null && (
              <div
                className="timeline-seek"
                style={{
                  left: `${fraction(Math.min(position, seekAt)) * 100}%`,
                  width: `${Math.abs(fraction(seekAt) - fraction(position)) * 100}%`,
                }}
              />
            )}
            {duration > 0 &&
              chapters
                .slice(1)
                .map((c) => (
                  <span
                    key={c.start_seconds}
                    className="timeline-chapter"
                    style={{ left: `${fraction(c.start_seconds) * 100}%` }}
                  />
                ))}
            <span className="timeline-thumb" style={{ left: `${fraction(shown) * 100}%` }} />
          </div>
        </div>
        <div className="controls-row">
          <span>
            {clock(shown)} <span className="muted">/ {clock(duration)}</span>
          </span>
          <span className="muted">−{clock(Math.max(0, duration - shown))}</span>
        </div>
        {layer === 'seeking' && (
          <p className="seek-hint">
            Left and Right to seek · OK to play from here · Back to go back to {clock(position)}
          </p>
        )}
        {showsButtons && playback && plan && (
          <div className="player-buttons">
            <div className="player-side">
              {chapters.length > 0 && (
                <button
                  className="chip"
                  data-key="chip-chapters"
                  onClick={() => openMenu('chapters')}
                >
                  <span className="chip-text">
                    {chapter >= 0 ? chapterName(chapters, chapter) : 'Chapters'}
                  </span>
                  <ChevronUpIcon />
                </button>
              )}
              {isEpisode && next && (
                <button className="chip" data-key="next-episode" onClick={playNext}>
                  <NextEpisodeIcon />
                  Next episode
                </button>
              )}
            </div>
            <div className="player-transport">
              {chapters.length > 0 && (
                <button
                  className="round"
                  aria-label="Previous chapter"
                  onClick={() => toChapter(previousChapter(chapters, position))}
                >
                  <PreviousChapterIcon />
                </button>
              )}
              <button
                className="round skip"
                aria-label="Back 10 seconds"
                onClick={() => playback.seekBy(-SEEK_STEP)}
              >
                <SkipIcon />
                <span>10</span>
              </button>
              <button
                className="round play"
                data-first=""
                data-key="play"
                aria-label={playback.paused() ? 'Play' : 'Pause'}
                onClick={() => playback.togglePause()}
              >
                {playback.paused() ? <PlayFilledIcon /> : <PauseIcon />}
              </button>
              <button
                className="round skip"
                aria-label="Forward 10 seconds"
                onClick={() => playback.seekBy(SEEK_STEP)}
              >
                <SkipIcon forward />
                <span>10</span>
              </button>
              {chapters.length > 0 && (
                <button
                  className="round"
                  aria-label="Next chapter"
                  disabled={nextChapter(chapters, position) === null}
                  onClick={() => toChapter(nextChapter(chapters, position))}
                >
                  <NextChapterIcon />
                </button>
              )}
            </div>
            <div className="player-side right">
              <button className="chip" data-key="chip-quality" onClick={() => openMenu('quality')}>
                <span className={`mode-dot ${plan.mode}`} />
                <span className="chip-text">{qualityChip(plan)}</span>
              </button>
              {plan.version.audio.length > 0 && (
                <button className="chip" data-key="chip-audio" onClick={() => openMenu('audio')}>
                  <AudioIcon />
                  <span className="chip-text">{audioLabel(plan)}</span>
                </button>
              )}
              <button
                className="chip"
                data-key="chip-subtitles"
                onClick={() => openMenu('subtitles')}
              >
                <CaptionsIcon />
                <span className="chip-text">
                  {playback.choice.subtitle !== NO_SUBTITLES
                    ? subtitlesLabel(plan, playback.choice)
                    : 'Subtitles off'}
                </span>
              </button>
            </div>
          </div>
        )}
      </div>
      {layer === 'menu' && menu && plan && playback && (
        <PlayerMenu
          menu={menu}
          listRef={listRef}
          plan={plan}
          versions={versions ?? [plan.version]}
          choice={playback.choice}
          chapters={chapters}
          chapter={chapter}
          onChoose={choose}
          forTitle={playback.forTitle}
          onForTitle={(on) => playback.rememberForTitle(on)}
          delay={playback.canDelaySubtitles() ? playback.subtitleDelay() : null}
          onDelay={(ms) => playback.delaySubtitles(ms)}
          onChapter={(seconds) => {
            playback.seekTo(seconds)
            closeMenu()
          }}
        />
      )}
      {layer === 'upNext' && upNext && (
        <UpNext
          episode={episodeLine(upNext)}
          still={pickArtwork(upNext.item_id, upNext.artwork, ['still'], token)}
          ended={ended}
          seconds={ended ? countdown : Math.ceil(duration - position) + COUNTDOWN_SECONDS}
          watched={fraction(position)}
          onPlay={playNext}
          onDismiss={() => setDismissed(true)}
        />
      )}
      {started && playback?.loading && !playback.error && (
        <div className="player-busy">
          <Spinner size={72} />
        </div>
      )}
      {(layer === 'loading' || layer === 'error') && (
        <div className="player-cover">
          {backdrop && (
            <img
              className="player-backdrop"
              src={backdrop}
              alt=""
              onError={() => setBackdropFailed(true)}
            />
          )}
          {layer === 'loading' ? (
            <>
              <header className="player-header">
                <button className="round" data-first="" aria-label="Back" onClick={onLeave}>
                  <BackIcon />
                </button>
              </header>
              <div className="center">
                <Spinner />
                <h1>{title}</h1>
                <p className="muted">
                  {[
                    isEpisode && context ? episodeLine(context) : null,
                    plan && plan.start_seconds > 0 ? `from ${clock(plan.start_seconds)}` : null,
                  ]
                    .filter(Boolean)
                    .join(' · ')}
                </p>
                {plan && <p className="player-mode">{MODES[plan.mode]}</p>}
              </div>
            </>
          ) : (
            <div className="center" role="alert">
              <AlertIcon />
              <h1>Playback stopped</h1>
              <p className="muted">
                {isEpisode && context ? episodeLine(context) : title} didn't play here
                {plan?.mode === 'transcode' ? ', even converted for this TV.' : '.'}
              </p>
              <p className="player-mode">{capitalise(playback?.error ?? '')}</p>
              <div className="actions">
                <button
                  className="primary"
                  data-first=""
                  onClick={() => playback?.retry(platform.caps())}
                >
                  Try again
                </button>
                <button onClick={onLeave}>Back</button>
              </div>
            </div>
          )}
        </div>
      )}
    </main>
  )
}

/**
 * The next episode, near the end: its picture with how long until it plays by
 * itself, and a thin line along the bottom for what's left of this one.
 */
function UpNext({
  episode,
  still,
  ended,
  seconds,
  watched,
  onPlay,
  onDismiss,
}: {
  episode: string
  still: string | null
  ended: boolean
  seconds: number
  watched: number
  onPlay: () => void
  onDismiss: () => void
}) {
  const span = UP_NEXT_SECONDS + COUNTDOWN_SECONDS
  const waited = Math.min(1, Math.max(0, (span - seconds) / span))
  return (
    <>
      <div className="up-next-shade" />
      <section className="up-next" aria-label="Up next">
        <div className="up-next-still">
          {still && <img src={still} alt="" />}
          <div className="up-next-wait">
            <div style={{ width: `${waited * 100}%` }} />
          </div>
        </div>
        <p className="up-next-label">Up next in {seconds}</p>
        <p className="up-next-title">{episode}</p>
        <div className="actions">
          <button className="primary" data-first="" onClick={onPlay}>
            <PlayFilledIcon size={24} />
            Play now
          </button>
          <button onClick={onDismiss}>{ended ? 'Back' : 'Keep watching'}</button>
        </div>
      </section>
      <div className="up-next-progress">
        <div style={{ width: `${watched * 100}%` }} />
      </div>
    </>
  )
}

/**
 * The frame where the seek has got to, over the timeline, with its time and
 * chapter. Placed in pixels: old TVs have no CSS `clamp()`.
 */
function Preview({
  frame,
  token,
  time,
  chapter,
  fraction,
  width,
}: {
  frame: ReturnType<typeof previewFrame>
  token: string | null
  time: string
  chapter: string | null
  fraction: number
  width: number
}) {
  const boxWidth = frame && token ? frame.width + 8 : 240
  const half = boxWidth / 2
  const center = width > 0 ? Math.min(Math.max(fraction * width, half), width - half) : half
  return (
    <div className="trickplay" style={{ left: `${center - half}px`, width: `${boxWidth}px` }}>
      {frame && token && (
        <div
          className="trickplay-frame"
          style={{
            width: `${frame.width}px`,
            height: `${frame.height}px`,
            backgroundImage: `url("${mediaUrl(frame.url, token)}")`,
            backgroundSize: `${frame.sheetWidth}px ${frame.sheetHeight}px`,
            backgroundPosition: `${-frame.x}px ${-frame.y}px`,
          }}
        />
      )}
      <span className="trickplay-time">{time}</span>
      {chapter && <span className="trickplay-chapter">{chapter}</span>}
    </div>
  )
}
