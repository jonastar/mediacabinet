import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import {
  api,
  type ClientCaps,
  type PlayChoice,
  type PlayerState,
  type PlayPlan,
} from '../api/client'
import { useApi } from '../api/useApi'
import { ReportDialog } from '../components/ReportProblem'
import { playbackCaps } from '../core/caps'
import { clock } from '../core/labels'
import { needsNewStream } from '../core/tracks'
import { episodeLabel } from '../lib/format'
import { navigate, useQueryParam } from '../lib/router'
import { EpisodeDrawer } from './player/EpisodeDrawer'
import * as Icon from './player/icons'
import { Meter } from './player/meter'
import { AudioMenu } from './player/AudioMenu'
import { QualityMenu } from './player/QualityMenu'
import { SettingsMenu } from './player/SettingsMenu'
import { SubtitlesMenu } from './player/SubtitlesMenu'
import { ShortcutsMenu } from './player/ShortcutsMenu'
import { StatsPanel } from './player/StatsPanel'
import { audioLabel, qualityLabel, subtitlesLabel } from './player/trackLabels'
import { useFallback } from './player/useFallback'
import { preloadHls, useSource } from './player/useSource'
import { useStats } from './player/useStats'
import styles from './player/Player.module.css'

/** How often progress is saved, and the server told the player is still open. */
const REPORT_EVERY_MS = 10_000
const UP_NEXT_SECONDS = 10
const STATS_KEY = 'mc:player-stats'

/** Whether the stats panel was left open, so it stays open between episodes. */
function statsWereOpen(): boolean {
  try {
    return localStorage.getItem(STATS_KEY) === '1'
  } catch {
    return false
  }
}

const VOLUME_KEY = 'mc:player-volume'
/** How much the up and down keys change the volume. */
const VOLUME_STEP = 0.05
/** How long the volume slider stays open after a change from a key or elsewhere. */
const VOLUME_SHOWN_MS = 1500

/** The volume and mute last set, so they carry over to the next video. */
function savedVolume(): { volume: number; muted: boolean } {
  try {
    const saved = JSON.parse(localStorage.getItem(VOLUME_KEY) ?? 'null')
    if (typeof saved?.volume === 'number' && saved.volume >= 0 && saved.volume <= 1) {
      return { volume: saved.volume, muted: saved.muted === true }
    }
  } catch {
    // Nothing usable saved.
  }
  return { volume: 1, muted: false }
}

type Menu = 'quality' | 'audio' | 'subtitles' | 'settings' | 'shortcuts'

/** The end of the buffered range the playhead is in, in the video's time. */
function bufferedEnd(video: HTMLVideoElement): number {
  const t = video.currentTime
  for (let i = 0; i < video.buffered.length; i++) {
    if (video.buffered.start(i) <= t + 0.5 && video.buffered.end(i) >= t) {
      return video.buffered.end(i)
    }
  }
  return t
}

function title(plan: PlayPlan) {
  const c = plan.context
  if (c.kind === 'episode') {
    return {
      main: c.series_title ?? c.title,
      sub: `${c.number ? `${episodeLabel(c.number)} · ` : ''}${c.title}`,
    }
  }
  return { main: c.title, sub: c.year ? String(c.year) : null }
}

/**
 * Full-screen player for an episode or movie. The server decides how the file
 * is sent; an HLS stream may start partway into the file (`offset_seconds`), so
 * positions here are always in the file's time.
 */
export function PlayerPage({ id }: { id: number }) {
  const fileParam = useQueryParam('file')
  const fromStart = useQueryParam('start') === '0'
  const videoRef = useRef<HTMLVideoElement>(null)
  const frameRef = useRef<HTMLDivElement>(null)
  const controlsRef = useRef<HTMLDivElement>(null)
  const versions = useApi(`versions:${id}`, () => api.versions(id))

  const [plan, setPlan] = useState<PlayPlan | null>(null)
  const [choice, setChoice] = useState<PlayChoice>({})
  const [error, setError] = useState<string | null>(null)
  /** The video's own time; add the plan's offset for the file's. */
  const [time, setTime] = useState(0)
  /** How far the stream can be seeked without restarting, in the video's time. */
  const [ready, setReady] = useState(0)
  /** How far a direct-played file is buffered, in its time. */
  const [buffered, setBuffered] = useState(0)
  const [videoDuration, setVideoDuration] = useState(0)
  const [restartingAt, setRestartingAt] = useState<number | null>(null)
  const [scrub, setScrub] = useState<number | null>(null)
  const [playing, setPlaying] = useState(false)
  const [waiting, setWaiting] = useState(true)
  const [initialVolume] = useState(savedVolume)
  const [volume, setVolume] = useState(initialVolume.volume)
  const [muted, setMuted] = useState(initialVolume.muted)
  /** Opens the volume slider for a moment after the volume changes. */
  const [volumeShown, setVolumeShown] = useState(false)
  const [menu, setMenu] = useState<Menu | null>(null)
  const [drawerOpen, setDrawerOpen] = useState(false)
  const [speed, setSpeed] = useState(1)
  /** Moves text subtitles later (positive) or earlier, in milliseconds. */
  const [subtitleDelay, setSubtitleDelay] = useState(0)
  const [reporting, setReporting] = useState(false)
  const [idle, setIdle] = useState(false)
  const [fullscreen, setFullscreen] = useState(false)
  const [countdown, setCountdown] = useState<number | null>(null)
  const [statsOpen, setStatsOpen] = useState(statsWereOpen)
  const [meter] = useState(() => new Meter())

  // Latest values for callbacks that outlive a render (unmount, timers).
  const planRef = useRef<PlayPlan | null>(null)
  const choiceRef = useRef<PlayChoice>({})
  const positionRef = useRef(0)
  const requestRef = useRef(0)
  const retriesRef = useRef(0)
  const capsRef = useRef(playbackCaps())
  /** A seek waiting to restart the stream, and where it goes. */
  const restartTimer = useRef<number | undefined>(undefined)
  const restartTarget = useRef<number | null>(null)

  const load = useCallback(
    (next: PlayChoice, at?: number) => {
      const request = ++requestRef.current
      meter.begin()
      return api.play(id, next, capsRef.current, at).then(
        (p) => {
          if (request !== requestRef.current) {
            // Overtaken by a later request.
            if (p.session_id) {
              api.stopPlay(p.session_id).catch(() => undefined)
            }
            return
          }
          meter.mark('planned')
          const old = planRef.current
          if (old?.session_id && old.session_id !== p.session_id) {
            api.stopPlay(old.session_id).catch(() => undefined)
          }
          const settled = {
            ...next,
            file_id: p.version.file_id,
            audio_stream: p.audio_stream ?? undefined,
          }
          planRef.current = p
          choiceRef.current = settled
          restartTarget.current = null
          positionRef.current = p.start_seconds
          setPlan(p)
          setChoice(settled)
          setTime(0)
          setReady(0)
          setBuffered(0)
          setRestartingAt(null)
          setError(null)
          setCountdown(null)
        },
        (e: Error) => {
          if (request === requestRef.current) {
            setRestartingAt(null)
            setError(e.message)
          }
        },
      )
    },
    [id, meter],
  )

  useEffect(preloadHls, [])

  // Start at the volume last used; changes are saved from the video's volumechange.
  useLayoutEffect(() => {
    const video = videoRef.current
    if (video) {
      video.volume = initialVolume.volume
      video.muted = initialVolume.muted
    }
  }, [initialVolume])

  /** Sets the volume, unmuting unless it's set to nothing. */
  const changeVolume = (to: number) => {
    const video = videoRef.current
    if (video) {
      video.volume = Math.min(Math.max(to, 0), 1)
      video.muted = video.volume === 0
    }
  }

  /** Unmuting from nothing starts at half volume, so it can be heard. */
  const toggleMute = () => {
    const video = videoRef.current
    if (!video) {
      return
    }
    if (video.muted && video.volume === 0) {
      changeVolume(0.5)
    } else {
      video.muted = !video.muted
    }
  }

  useEffect(() => {
    load({ file_id: fileParam ? Number(fileParam) : undefined }, fromStart ? 0 : undefined)
  }, [load, fileParam, fromStart])

  const report = useCallback(
    (position = positionRef.current, state?: PlayerState) => {
      const p = planRef.current
      if (p) {
        const now = state ?? (videoRef.current?.paused === false ? 'playing' : 'paused')
        api.progress(id, position, p.version.duration_seconds, now).catch(() => undefined)
      }
    },
    [id],
  )

  // Save the position and stop the stream when leaving, however that happens.
  useEffect(() => {
    const leave = () => {
      report(undefined, 'stopped')
      const session = planRef.current?.session_id
      if (session) {
        api.stopPlay(session).catch(() => undefined)
      }
    }
    window.addEventListener('pagehide', leave)
    return () => {
      window.removeEventListener('pagehide', leave)
      leave()
    }
  }, [report])

  // Paused too, so what's playing now on Activity keeps showing it.
  useEffect(() => {
    const timer = window.setInterval(() => report(), REPORT_EVERY_MS)
    return () => window.clearInterval(timer)
  }, [report])

  const restart = useCallback(() => {
    setRestartingAt(positionRef.current)
    load(choiceRef.current, positionRef.current)
  }, [load])
  const currentCaps = useCallback(() => capsRef.current, [])
  const restartWith = useCallback(
    (caps: ClientCaps) => {
      capsRef.current = caps
      restart()
    },
    [restart],
  )
  const giveUp = useCallback((message: string) => {
    setError(`Playback stopped: ${message}`)
  }, [])
  const fallback = useFallback(videoRef, plan, currentCaps, restartWith, giveUp)
  const { decodeFailed } = fallback

  const onFatal = useCallback(
    (message: string, cause: 'network' | 'decode') => {
      if (cause === 'decode') {
        decodeFailed(message)
        return
      }
      // A stream that ended on the server (idle too long) restarts where it was.
      if (retriesRef.current < 2) {
        retriesRef.current += 1
        restart()
      } else {
        giveUp(message)
      }
    },
    [decodeFailed, restart, giveUp],
  )
  useSource(videoRef, plan, onFatal, meter)
  const snapshot = useStats(videoRef, plan, meter, statsOpen)

  const toggleStats = () => {
    setMenu(null)
    setStatsOpen((open) => {
      try {
        localStorage.setItem(STATS_KEY, open ? '0' : '1')
      } catch {
        // Not remembered; it still toggles.
      }
      return !open
    })
  }

  const offset = plan?.offset_seconds ?? 0
  const duration = plan?.version.duration_seconds ?? offset + videoDuration
  const position = scrub ?? restartingAt ?? offset + time
  const next = plan?.context.next ?? null
  const seriesId = plan?.context.kind === 'episode' ? (plan.context.series_id ?? null) : null
  const hasEpisodes = seriesId !== null

  const subtitle = plan?.subtitles.find((s) => s.id === choice.subtitle && s.url) ?? null
  const subtitleUrl = subtitle?.url ?? null
  useEffect(() => {
    const video = videoRef.current
    if (!video) {
      return
    }
    for (const track of Array.from(video.textTracks)) {
      track.mode = subtitleUrl ? 'showing' : 'disabled'
    }
  }, [subtitleUrl])

  // Subtitle delay: each cue moves from where the file has it.
  const cueTimes = useRef(new WeakMap<TextTrackCue, [number, number]>())
  const delayRef = useRef(0)
  const shiftCues = useCallback(() => {
    const video = videoRef.current
    if (!video) {
      return
    }
    const d = delayRef.current / 1000
    for (const track of Array.from(video.textTracks)) {
      for (const cue of Array.from(track.cues ?? [])) {
        let times = cueTimes.current.get(cue)
        if (!times) {
          times = [cue.startTime, cue.endTime]
          cueTimes.current.set(cue, times)
        }
        cue.startTime = Math.max(0, times[0] + d)
        cue.endTime = Math.max(0, times[1] + d)
      }
    }
  }, [])
  useEffect(() => {
    delayRef.current = subtitleDelay
    shiftCues()
  }, [subtitleDelay, shiftCues])

  // The speed outlasts a new stream.
  useEffect(() => {
    const video = videoRef.current
    if (video) {
      video.defaultPlaybackRate = speed
      video.playbackRate = speed
    }
  }, [speed, plan])

  // A click anywhere but the controls closes the open menu.
  useEffect(() => {
    if (!menu) {
      return
    }
    const close = (e: PointerEvent) => {
      if (!(e.target instanceof Node && controlsRef.current?.contains(e.target))) {
        setMenu(null)
      }
    }
    document.addEventListener('pointerdown', close)
    return () => document.removeEventListener('pointerdown', close)
  }, [menu])

  // The open menu lines up with the right edge of its button, as far as it fits.
  useLayoutEffect(() => {
    const controls = controlsRef.current
    // Shortcuts open from Settings, so they line up with its button.
    const opener = menu === 'shortcuts' ? 'settings' : menu
    const button = controls?.querySelector<HTMLElement>(`[data-menu="${opener}"]`)
    const popup = controls?.querySelector<HTMLElement>('[role="menu"]')
    if (!controls || !button || !popup) {
      return
    }
    const box = controls.getBoundingClientRect()
    const right = box.right - button.getBoundingClientRect().right
    const room = box.width - popup.offsetWidth
    popup.style.setProperty('--menu-right', `${Math.max(0, Math.min(right, room))}px`)
  }, [menu, plan])

  // Counting down to the next episode.
  useEffect(() => {
    if (countdown === null || !next) {
      return
    }
    if (countdown <= 0) {
      navigate(`/play/${next.item_id}`, { replace: true })
      return
    }
    const timer = window.setTimeout(() => setCountdown((c) => (c === null ? null : c - 1)), 1000)
    return () => window.clearTimeout(timer)
  }, [countdown, next])

  useEffect(() => {
    const onChange = () => setFullscreen(document.fullscreenElement !== null)
    document.addEventListener('fullscreenchange', onChange)
    return () => document.removeEventListener('fullscreenchange', onChange)
  }, [])

  // Controls fade after a few still seconds while playing.
  const idleTimer = useRef<number | undefined>(undefined)
  const wake = () => {
    setIdle(false)
    window.clearTimeout(idleTimer.current)
    idleTimer.current = window.setTimeout(() => setIdle(true), 3000)
  }
  useEffect(() => () => window.clearTimeout(idleTimer.current), [])

  const volumeTimer = useRef<number | undefined>(undefined)
  const showVolume = () => {
    wake()
    setVolumeShown(true)
    window.clearTimeout(volumeTimer.current)
    volumeTimer.current = window.setTimeout(() => setVolumeShown(false), VOLUME_SHOWN_MS)
  }
  useEffect(() => () => window.clearTimeout(volumeTimer.current), [])

  useEffect(() => () => window.clearTimeout(restartTimer.current), [])

  /** The current position in the file, including seeks not shown yet. */
  const now = () =>
    restartTarget.current ?? (plan?.offset_seconds ?? 0) + (videoRef.current?.currentTime ?? 0)

  const seek = (target: number) => {
    const video = videoRef.current
    if (!video || !plan) {
      return
    }
    const t = Math.min(Math.max(target, 0), Math.max(duration - 1, 0))
    const local = t - plan.offset_seconds
    if (plan.mode === 'direct' || (local >= 0 && local <= ready)) {
      window.clearTimeout(restartTimer.current)
      restartTarget.current = null
      setRestartingAt(null)
      video.currentTime = Math.max(local, 0)
      return
    }
    // Not converted yet (or before this stream's start): start again from
    // there, once the seeking settles.
    setRestartingAt(t)
    restartTarget.current = t
    window.clearTimeout(restartTimer.current)
    restartTimer.current = window.setTimeout(() => load(choiceRef.current, t), 400)
  }

  const toggle = () => {
    const video = videoRef.current
    if (!video) {
      return
    }
    if (video.paused) {
      video.play().catch(() => undefined)
    } else {
      video.pause()
    }
  }

  const toggleFullscreen = () => {
    if (document.fullscreenElement) {
      document.exitFullscreen().catch(() => undefined)
    } else {
      frameRef.current?.requestFullscreen().catch(() => undefined)
    }
  }

  const back = () => {
    const c = plan?.context
    if (c?.series_id) {
      navigate(`/tv/${c.series_id}`)
    } else if (c) {
      navigate(`/movies/${c.item_id}`)
    } else {
      window.history.back()
    }
  }

  const change = (nextChoice: PlayChoice) => {
    if (!plan) {
      return
    }
    if (!needsNewStream(plan, choice, nextChoice)) {
      choiceRef.current = nextChoice
      setChoice(nextChoice)
      return
    }
    setRestartingAt(position)
    load(nextChoice, position)
  }

  const commitScrub = () => {
    if (scrub !== null) {
      seek(scrub)
      setScrub(null)
    }
  }

  const onKey = (e: KeyboardEvent) => {
    if (e.target instanceof HTMLInputElement || e.target instanceof HTMLButtonElement) {
      if (e.key === ' ' || e.key === 'Enter' || e.target instanceof HTMLInputElement) {
        return
      }
    }
    const keys: Record<string, () => void> = {
      ' ': toggle,
      k: toggle,
      ArrowLeft: () => seek(now() - 10),
      ArrowRight: () => seek(now() + 30),
      ArrowUp: () => changeVolume((muted ? 0 : volume) + VOLUME_STEP),
      ArrowDown: () => changeVolume((muted ? 0 : volume) - VOLUME_STEP),
      f: toggleFullscreen,
      i: toggleStats,
      c: () => setMenu((m) => (m === 'subtitles' ? null : 'subtitles')),
      e: () => {
        if (hasEpisodes) {
          setMenu(null)
          setDrawerOpen((open) => !open)
        }
      },
      m: toggleMute,
      '?': () => setMenu((m) => (m === 'shortcuts' ? null : 'shortcuts')),
      Escape: () => {
        if (menu) {
          setMenu(null)
        } else {
          setDrawerOpen(false)
        }
      },
    }
    const action = keys[e.key]
    if (action) {
      e.preventDefault()
      wake()
      action()
    }
  }

  // Shortcuts work whatever has focus; the listener calls the latest handler.
  const keyRef = useRef(onKey)
  useEffect(() => {
    keyRef.current = onKey
  })
  useEffect(() => {
    const listener = (e: KeyboardEvent) => keyRef.current(e)
    window.addEventListener('keydown', listener)
    return () => window.removeEventListener('keydown', listener)
  }, [])

  const pct = (seconds: number) => `${duration > 0 ? (seconds / duration) * 100 : 0}%`
  const heading = plan ? title(plan) : null
  const hideControls = idle && playing && !menu && !drawerOpen && countdown === null
  const loadedTo = plan?.mode === 'direct' ? buffered : offset + Math.max(ready, time)
  const toggleMenu = (which: Menu) => setMenu((m) => (m === which ? null : which))
  const playNext = () => {
    if (next) {
      navigate(`/play/${next.item_id}`, { replace: true })
    }
  }

  return (
    <div
      ref={frameRef}
      className={styles.frame}
      data-idle={hideControls}
      data-drawer={hasEpisodes && drawerOpen}
      data-menu={menu !== null}
      onPointerMove={wake}
    >
      <video
        ref={videoRef}
        className={styles.video}
        playsInline
        onClick={toggle}
        onDoubleClick={toggleFullscreen}
        onTimeUpdate={(e) => {
          const v = e.currentTarget
          setTime(v.currentTime)
          positionRef.current = offset + v.currentTime
          if (v.seekable.length > 0) {
            setReady(v.seekable.end(v.seekable.length - 1))
          }
          if (v.currentTime > 5) {
            retriesRef.current = 0
          }
        }}
        onProgress={(e) => setBuffered(bufferedEnd(e.currentTarget))}
        onDurationChange={(e) =>
          setVideoDuration(Number.isFinite(e.currentTarget.duration) ? e.currentTarget.duration : 0)
        }
        onLoadedMetadata={(e) => {
          meter.mark('metadata')
          e.currentTarget.playbackRate = speed
        }}
        onPlay={() => setPlaying(true)}
        onPause={() => {
          setPlaying(false)
          report()
        }}
        onWaiting={(e) => {
          setWaiting(true)
          meter.waiting(e.currentTarget.seeking)
        }}
        onPlaying={() => {
          setWaiting(false)
          meter.playing()
        }}
        onCanPlay={() => setWaiting(false)}
        onVolumeChange={(e) => {
          const { volume: to, muted: nowMuted } = e.currentTarget
          // The saved volume set on opening isn't a change to show.
          if (to !== volume || nowMuted !== muted) {
            showVolume()
          }
          setVolume(to)
          setMuted(nowMuted)
          try {
            localStorage.setItem(VOLUME_KEY, JSON.stringify({ volume: to, muted: nowMuted }))
          } catch {
            // Not remembered; it still changes.
          }
        }}
        onEnded={() => {
          setPlaying(false)
          report(duration)
          if (next) {
            setCountdown(UP_NEXT_SECONDS)
          }
        }}
        onError={(e) => {
          if (plan?.mode === 'direct') {
            const network = e.currentTarget.error?.code === MediaError.MEDIA_ERR_NETWORK
            onFatal('the browser could not read the file', network ? 'network' : 'decode')
          }
        }}
      >
        {subtitle?.url && (
          <track
            key={subtitle.url}
            kind="subtitles"
            src={subtitle.url}
            srcLang={subtitle.language ?? undefined}
            label="Subtitles"
            default
            onLoad={shiftCues}
          />
        )}
      </video>

      {(waiting || restartingAt !== null) && !error && (
        <div className={styles.spinner} role="status" aria-label="Loading" />
      )}

      <div className={styles.chrome}>
        <div className={styles.scrimTop} />
        <div className={styles.scrimBottom} />

        <header className={styles.top}>
          <button
            type="button"
            className={`${styles.icon} ${styles.glass}`}
            aria-label={heading ? `Back to ${heading.main}` : 'Back'}
            onClick={back}
          >
            <Icon.ChevronLeft />
          </button>
          {heading && (
            <div className={styles.titles}>
              <h1>{heading.main}</h1>
              {heading.sub && <p>{heading.sub}</p>}
            </div>
          )}
        </header>

        <div ref={controlsRef} className={styles.controls}>
          {plan && menu === 'quality' && (
            <QualityMenu
              plan={plan}
              versions={versions.data ?? [plan.version]}
              choice={choice}
              onChange={(c) => {
                setMenu(null)
                change(c)
              }}
            />
          )}
          {plan && menu === 'audio' && <AudioMenu plan={plan} choice={choice} onChange={change} />}
          {plan && menu === 'subtitles' && (
            <SubtitlesMenu
              plan={plan}
              choice={choice}
              onChange={change}
              delay={subtitleDelay}
              onDelay={setSubtitleDelay}
              canDelay={subtitleUrl !== null}
            />
          )}
          {menu === 'settings' && (
            <SettingsMenu
              speed={speed}
              onSpeed={setSpeed}
              info={statsOpen}
              onInfo={toggleStats}
              onShortcuts={() => setMenu('shortcuts')}
              onReport={() => {
                setMenu(null)
                videoRef.current?.pause()
                setReporting(true)
              }}
            />
          )}

          {menu === 'shortcuts' && (
            <ShortcutsMenu episodes={hasEpisodes} onBack={() => setMenu('settings')} />
          )}

          <div className={styles.timeline}>
            <div className={styles.track} aria-hidden="true">
              {plan && (
                <div
                  className={styles.loaded}
                  style={{
                    left: pct(plan.mode === 'direct' ? 0 : offset),
                    width: pct(Math.max(loadedTo - (plan.mode === 'direct' ? 0 : offset), 0)),
                  }}
                />
              )}
              <div className={styles.played} style={{ width: pct(position) }} />
            </div>
            <input
              type="range"
              className={styles.range}
              min={0}
              max={Math.max(Math.floor(duration), 1)}
              step={1}
              value={Math.floor(position)}
              aria-label="Position"
              aria-valuetext={`${clock(position)} of ${clock(duration)}`}
              onChange={(e) => setScrub(Number(e.target.value))}
              onPointerUp={commitScrub}
              onKeyUp={commitScrub}
            />
          </div>

          <div className={styles.row}>
            <div className={styles.group}>
              <button
                type="button"
                className={styles.icon}
                aria-label={playing ? 'Pause' : 'Play'}
                onClick={toggle}
              >
                {playing ? <Icon.Pause /> : <Icon.Play />}
              </button>
              {next && (
                <button
                  type="button"
                  className={styles.icon}
                  aria-label="Next episode"
                  title={`Next: ${next.title}`}
                  onClick={playNext}
                >
                  <Icon.Next />
                </button>
              )}
              <div className={styles.volume} data-shown={volumeShown || undefined}>
                <button
                  type="button"
                  className={styles.icon}
                  aria-label={muted ? 'Unmute' : 'Mute'}
                  onClick={toggleMute}
                >
                  <Icon.Volume muted={muted || volume === 0} low={volume < 0.5} />
                </button>
                <div className={styles.volumeSlider}>
                  <div className={styles.volumeTrack} aria-hidden="true">
                    <div
                      className={styles.played}
                      style={{ width: `${(muted ? 0 : volume) * 100}%` }}
                    />
                  </div>
                  <input
                    type="range"
                    className={styles.range}
                    min={0}
                    max={100}
                    step={1}
                    value={Math.round((muted ? 0 : volume) * 100)}
                    aria-label="Volume"
                    aria-valuetext={muted ? 'Muted' : `${Math.round(volume * 100)}%`}
                    onChange={(e) => changeVolume(Number(e.target.value) / 100)}
                  />
                </div>
              </div>
              <span className={styles.time}>
                <b>{clock(position)}</b> <span>/ {clock(duration)}</span>
              </span>
              {speed !== 1 && <span className={styles.speedBadge}>{speed}×</span>}
            </div>
            <div className={styles.group}>
              {plan && (
                <button
                  type="button"
                  className={styles.pill}
                  aria-haspopup="menu"
                  aria-expanded={menu === 'quality'}
                  data-menu="quality"
                  onClick={() => toggleMenu('quality')}
                >
                  <span
                    className={styles.dot}
                    data-tone={plan.mode === 'transcode' ? 'warn' : undefined}
                    aria-hidden="true"
                  />
                  {qualityLabel(plan)}
                  <Icon.ChevronUp />
                </button>
              )}
              <button
                type="button"
                className={styles.textButton}
                aria-haspopup="menu"
                aria-expanded={menu === 'audio'}
                data-menu="audio"
                aria-label={plan ? `Audio: ${audioLabel(plan)}` : 'Audio'}
                disabled={!plan || plan.version.audio.length === 0}
                onClick={() => toggleMenu('audio')}
              >
                <Icon.AudioTrack />
                {plan && <span className={styles.label}>{audioLabel(plan)}</span>}
              </button>
              <button
                type="button"
                className={styles.textButton}
                aria-haspopup="menu"
                aria-expanded={menu === 'subtitles'}
                data-menu="subtitles"
                aria-label={plan ? `Subtitles: ${subtitlesLabel(plan, choice)}` : 'Subtitles'}
                disabled={!plan}
                onClick={() => toggleMenu('subtitles')}
              >
                <Icon.Subtitles />
                {plan && <span className={styles.label}>{subtitlesLabel(plan, choice)}</span>}
              </button>
              {hasEpisodes && (
                <button
                  type="button"
                  className={styles.icon}
                  aria-label="Episodes"
                  aria-expanded={drawerOpen}
                  onClick={() => {
                    setMenu(null)
                    setDrawerOpen((open) => !open)
                  }}
                >
                  <Icon.Panel />
                </button>
              )}
              <button
                type="button"
                className={styles.icon}
                aria-label="Settings"
                aria-haspopup="menu"
                aria-expanded={menu === 'settings' || menu === 'shortcuts'}
                data-menu="settings"
                onClick={() =>
                  setMenu((m) => (m === 'settings' || m === 'shortcuts' ? null : 'settings'))
                }
              >
                <Icon.Gear />
              </button>
              <button
                type="button"
                className={styles.icon}
                aria-label={fullscreen ? 'Exit full screen' : 'Full screen'}
                onClick={toggleFullscreen}
              >
                <Icon.Fullscreen on={fullscreen} />
              </button>
            </div>
          </div>
        </div>

        {hasEpisodes && (
          <button
            type="button"
            className={styles.drawerTab}
            aria-label="Show episodes"
            onClick={() => setDrawerOpen(true)}
          >
            <Icon.ChevronLeft size={16} />
            <span>EPISODES</span>
          </button>
        )}
      </div>

      {statsOpen && plan && <StatsPanel plan={plan} snapshot={snapshot} onClose={toggleStats} />}

      {seriesId !== null && plan && (
        <EpisodeDrawer
          seriesId={seriesId}
          seriesTitle={plan.context.series_title ?? plan.context.title}
          currentId={plan.context.item_id}
          position={position}
          open={drawerOpen}
          onClose={() => setDrawerOpen(false)}
        />
      )}

      {countdown !== null && next && (
        <section className={styles.upNext} aria-label="Up next">
          <span className={styles.upNextLabel}>Up next in {countdown}</span>
          <b>
            {next.number ? `${episodeLabel(next.number)} · ` : ''}
            {next.title}
          </b>
          <div className={styles.actions}>
            <button
              type="button"
              className={`${styles.action} ${styles.primary}`}
              onClick={playNext}
            >
              Play now
            </button>
            <button type="button" className={styles.action} onClick={() => setCountdown(null)}>
              Cancel
            </button>
          </div>
        </section>
      )}

      {error && (
        <div className={styles.error} role="alert">
          <p>{error}</p>
          <div className={styles.actions}>
            <button
              type="button"
              className={styles.action}
              onClick={() => {
                retriesRef.current = 0
                capsRef.current = playbackCaps()
                fallback.reset()
                setError(null)
                load(choiceRef.current, positionRef.current)
              }}
            >
              Try again
            </button>
            <button type="button" className={styles.action} onClick={back}>
              Back
            </button>
          </div>
        </div>
      )}

      {reporting && (
        <ReportDialog
          title={heading?.main ?? 'this'}
          position={clock(position)}
          onClose={() => setReporting(false)}
        />
      )}
    </div>
  )
}
