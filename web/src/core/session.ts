import type { components } from '../api/schema.d.ts'
import { nextFailure, without, type Failure } from './fallback.ts'
import { attachStream, startPlaying, type StreamOptions } from './stream.ts'
import {
  MAX_SUBTITLE_DELAY_MS,
  needsNewStream,
  NO_SUBTITLES,
  pickedTracks,
  type PlayChoice,
} from './tracks.ts'
import { NO_PICTURE_SECONDS, watchForPicture } from './watchdog.ts'

type ClientCaps = components['schemas']['ClientCaps']
type PlayPlan = components['schemas']['PlayPlan']
type PlayerState = components['schemas']['PlayerState']
type PickedTracks = components['schemas']['PickedTracks']
type SubtitleDelay = components['schemas']['SubtitleDelay']

/** The server calls a session needs. */
export interface SessionApi {
  /** Starts a playback session, ending the one this device had. */
  play: (
    itemId: number,
    choice: PlayChoice,
    caps: ClientCaps,
    startSeconds?: number,
  ) => Promise<PlayPlan>
  /** Changes how a session plays; its stream's URL changes. */
  replan: (
    sessionId: string,
    choice: PlayChoice,
    caps: ClientCaps,
    startSeconds?: number,
  ) => Promise<PlayPlan>
  /** Remembers the audio and subtitles picked, for the title or its library. */
  saveTracks: (sessionId: string, picked: PickedTracks) => Promise<unknown>
  /** Remembers how much later or earlier a file's subtitles are shown. */
  saveSubtitleDelay: (delay: SubtitleDelay) => Promise<unknown>
  stop: (sessionId: string) => Promise<unknown>
  progress: (
    sessionId: string,
    position: number,
    duration?: number | null,
    state?: PlayerState,
  ) => Promise<unknown>
}

/** Whether a failed request says its session is gone (404). */
function sessionGone(err: unknown): boolean {
  return (err as { status?: number } | null)?.status === 404
}

/**
 * A plan for `itemId`: a new plan for the session in `current` when it plays
 * the same item, else a new session. A session the server no longer has (it
 * restarted, or the session went quiet) is replaced by a new one, unless the
 * plan isn't `wanted` any more: a new session ends the one this device has,
 * which may be the next video's by then.
 */
function requestPlan(
  api: SessionApi,
  itemId: number,
  current: PlayPlan | null,
  choice: PlayChoice,
  caps: ClientCaps,
  startSeconds: number | undefined,
  wanted: () => boolean,
): Promise<PlayPlan> {
  if (!current || current.context.item_id !== itemId) {
    return api.play(itemId, choice, caps, startSeconds)
  }
  return api.replan(current.session_id, choice, caps, startSeconds).catch((err: unknown) => {
    if (sessionGone(err) && wanted()) {
      return api.play(itemId, choice, caps, startSeconds)
    }
    throw err
  })
}

export interface SessionOptions extends Pick<
  StreamOptions,
  'loadHls' | 'hlsConfig' | 'onPlayer' | 'fileUrl' | 'playlistUrl'
> {
  video: HTMLVideoElement
  itemId: number
  api: SessionApi
  /** What to ask for first. */
  caps: ClientCaps
  /** What to play first, such as one version; the server picks the rest. */
  choice?: PlayChoice
  /** Called with what turned out not to play, once something else did. */
  remember: (failures: Failure[]) => void
  /** The quality last picked on this device: the most to ask for until one is picked here. */
  qualityLimit?: string | null
  /** Called with a quality's id when one is picked. */
  rememberQuality?: (id: string) => void
  /** Called when a stream is asked for, and when its plan is in place. */
  onStep?: (step: 'asked' | 'planned') => void
  /** Called whenever there's something new to show. */
  onChange: () => void
}

/** Between reports; pausing and playing are reported right away. */
const REPORT_EVERY_MS = 30000
/** Waits for more presses, so seeking doesn't start a stream per press. */
const SEEK_SETTLE_MS = 600
/** Waits for more presses, so moving subtitles doesn't save, or start a stream, per press. */
const DELAY_SETTLE_MS = 600
const NETWORK_RETRIES = 2
const RETRIES_FORGIVEN_AFTER_MS = 5 * 60 * 1000

/**
 * Playing one item: asks the server how, attaches the stream, recovers from
 * failures, seeks past what's converted, and reports progress. It has no UI, so
 * each app draws its own controls from `plan`, `position()` and `error`.
 *
 * Times here are the file's, while the video's start at `offset_seconds` (zero
 * unless the playlist grows as ffmpeg works).
 */
export class PlaybackSession {
  plan: PlayPlan | null = null
  /** The version, quality, audio and subtitles in use. */
  choice: PlayChoice = {}
  /** Audio and subtitles are remembered for this show or movie, not for its library. */
  forTitle = false
  /** Why playback stopped, such as `no picture after 8 seconds`; the app says that it stopped. */
  error: string | null = null
  /** The error came from playing, not from asking the server. */
  broke = false
  /** A request is out, or a seek is waiting to become one. */
  loading = true
  /** A request is out: the server replaces the stream playing now. */
  private requesting = false

  private readonly options: SessionOptions
  private caps: ClientCaps
  private unproven: Failure[] = []
  private started = false
  private retries = 0
  private lastRetryAt = 0
  private request = 0
  private seekTarget: number | null = null
  private seekTimer: number | undefined
  private reportTimer: number | undefined
  /** What the server was last told. */
  private reported: PlayerState | null = null
  private detach = () => {}
  private unwatch = () => {}
  /** Subtitle delays set here, by file and track: newer than the plan's. */
  private delays: Record<string, number> = {}
  /** One not sent yet, while the presses go on. */
  private unsavedDelay: SubtitleDelay | null = null
  private delayTimer: number | undefined
  /** One on its way: a plan asked for before it's saved wouldn't have it. */
  private savingDelay: Promise<unknown> | null = null
  private lastPosition = 0
  /** Where `start` was asked to begin; undefined is where the viewer left off. */
  private startAt: number | undefined

  constructor(options: SessionOptions) {
    this.options = options
    this.caps = options.caps
    this.choice = options.choice ?? {}
  }

  /** Starts playing, at `at` or from where the viewer left off. */
  start(at?: number) {
    this.startAt = at
    this.reportTimer = window.setInterval(() => this.report(), REPORT_EVERY_MS)
    this.options.video.addEventListener('play', this.reportChange)
    this.options.video.addEventListener('pause', this.reportChange)
    this.load(at)
  }

  /** Where playback is in the file; where it's headed while a seek is pending. */
  position(): number {
    if (this.seekTarget !== null) {
      return this.seekTarget
    }
    if (!this.plan) {
      return 0
    }
    if (this.options.video.readyState === 0) {
      return this.lastPosition
    }
    this.lastPosition = this.options.video.currentTime + this.plan.offset_seconds
    return this.lastPosition
  }

  /**
   * Where a new stream continues. Until one has loaded there's no position, and
   * asking for 0 would lose the viewer's place.
   */
  private resumeAt(): number | undefined {
    return this.plan ? this.position() : this.startAt
  }

  duration(): number {
    return this.plan?.version.duration_seconds ?? 0
  }

  paused() {
    return this.options.video.paused
  }

  togglePause() {
    const { video } = this.options
    if (video.paused) {
      startPlaying(video)
    } else {
      video.pause()
    }
    this.options.onChange()
  }

  /** Moves by this many seconds, in steps that add up while keys are pressed. */
  seekBy(seconds: number) {
    this.seekTo(this.position() + seconds)
  }

  seekTo(target: number) {
    const plan = this.plan
    if (!plan) {
      return
    }
    const { video } = this.options
    const end = this.duration() || target
    const to = Math.min(Math.max(target, 0), end)
    const inStream = to - plan.offset_seconds
    const wholeFile = plan.mode === 'direct' || plan.full_length
    const converted = inStream >= 0 && inStream <= this.convertedUntil()
    if (!this.requesting && (wholeFile || converted)) {
      video.currentTime = wholeFile ? to : inStream
      this.cancelPendingSeek()
      this.loading = false
    } else {
      // Past what's converted, or in a stream about to be replaced, which would
      // start where it was asked to: a new one starts there, once the presses stop.
      this.seekTarget = to
      this.loading = true
      window.clearTimeout(this.seekTimer)
      this.seekTimer = window.setTimeout(() => this.load(to), SEEK_SETTLE_MS)
    }
    this.options.onChange()
  }

  /** The subtitles shown, unless they can't be moved: picture ones in a file of their own. */
  private shownSubtitles() {
    return this.plan?.subtitles.filter((s) => s.id === this.choice.subtitle)[0] ?? null
  }

  canDelaySubtitles(): boolean {
    return this.shownSubtitles() !== null
  }

  /** How much later than the file has them the subtitles are shown, in milliseconds. */
  subtitleDelay(): number {
    const shown = this.shownSubtitles()
    if (!this.plan || !shown) {
      return 0
    }
    return this.delays[`${this.plan.version.file_id}/${shown.id}`] ?? shown.delay_ms
  }

  /**
   * What to add to the times of text subtitles, which are the file's, for the
   * video's, in seconds.
   */
  subtitleShift(): number {
    return this.subtitleDelay() / 1000 - (this.plan?.offset_seconds ?? 0)
  }

  /**
   * Shows the subtitles this much later than the file has them, now and the next
   * time. Text moves at once; pictures are part of the video, so a new stream
   * starts once the presses stop.
   */
  delaySubtitles(ms: number) {
    const shown = this.shownSubtitles()
    if (!this.plan || !shown) {
      return
    }
    const file_id = this.plan.version.file_id
    const delay_ms = Math.min(Math.max(ms, -MAX_SUBTITLE_DELAY_MS), MAX_SUBTITLE_DELAY_MS)
    this.delays[`${file_id}/${shown.id}`] = delay_ms
    this.unsavedDelay = { file_id, subtitle: shown.id, delay_ms }
    window.clearTimeout(this.delayTimer)
    this.delayTimer = window.setTimeout(() => {
      this.saveDelay()
      if (!shown.url) {
        this.load(this.resumeAt())
      }
    }, DELAY_SETTLE_MS)
    this.options.onChange()
  }

  private saveDelay() {
    window.clearTimeout(this.delayTimer)
    if (!this.unsavedDelay) {
      return
    }
    const saving = this.options.api.saveSubtitleDelay(this.unsavedDelay).catch(() => undefined)
    this.unsavedDelay = null
    this.savingDelay = saving
    saving.then(() => {
      if (this.savingDelay === saving) {
        this.savingDelay = null
      }
    })
  }

  /** Changes the version, quality, audio or subtitles, restarting only if it has to. */
  choose(next: PlayChoice) {
    this.saveDelay()
    // Pictures on their way would be part of the video, whatever is picked now.
    const pictures =
      this.requesting &&
      next.subtitle !== this.choice.subtitle &&
      this.plan?.version.subtitles.some((t) => t.id === this.choice.subtitle && !t.text)
    const restart = !this.plan || pictures || needsNewStream(this.plan, this.choice, next)
    if (next.quality && next.quality !== this.choice.quality) {
      this.options.rememberQuality?.(next.quality)
    }
    const picked = pickedTracks(this.choice, next)
    if (this.plan && picked) {
      this.options.api
        .saveTracks(this.plan.session_id, { ...picked, for_title: this.forTitle })
        .catch(() => undefined)
    }
    this.choice = next
    if (restart) {
      this.load(this.resumeAt())
    } else {
      this.options.onChange()
    }
  }

  /**
   * Remembers the audio and subtitles in use for this show or movie; turned off,
   * its library's apply again, from the next video on.
   */
  rememberForTitle(on: boolean) {
    if (!this.plan) {
      return
    }
    const { audio_stream, subtitle } = this.choice
    this.forTitle = on
    this.options.onChange()
    this.options.api
      .saveTracks(
        this.plan.session_id,
        on ? { for_title: on, audio_stream, subtitle } : { for_title: on },
      )
      .catch(() => {
        this.forTitle = !on
        this.options.onChange()
      })
  }

  /** Tries again after an error, from what's remembered. */
  retry(caps: ClientCaps) {
    this.caps = caps
    this.unproven = []
    this.retries = 0
    this.lastRetryAt = 0
    this.error = null
    this.load(this.resumeAt())
  }

  /** Saves what isn't yet, when the page closes; `stopped` also ends the server's session. */
  leave() {
    this.saveDelay()
    this.report('stopped')
  }

  destroy() {
    this.request++
    this.leave()
    this.cancelPendingSeek()
    window.clearInterval(this.reportTimer)
    this.options.video.removeEventListener('play', this.reportChange)
    this.options.video.removeEventListener('pause', this.reportChange)
    this.unwatch()
    this.detach()
    this.plan = null
  }

  /** Saves the position, and tells the server whether it's playing, paused or done. */
  report(state: PlayerState = this.paused() ? 'paused' : 'playing') {
    if (this.plan) {
      const { api } = this.options
      const { session_id } = this.plan
      this.reported = state
      api
        .progress(session_id, this.position(), this.duration() || null, state)
        .catch((err: unknown) => {
          if (sessionGone(err) && state !== 'stopped') {
            this.renewSession(session_id)
          }
        })
    }
  }

  /**
   * Goes on in a new session when the server has ended this one, as after the
   * computer slept: without one, nothing more is saved. Not while paused, as a
   * new stream starts playing; playing again reports, and gets here.
   */
  private renewSession(gone: string) {
    const playingIt =
      this.plan?.session_id === gone &&
      !this.requesting &&
      this.seekTarget === null &&
      !this.error &&
      !this.paused()
    if (playingIt && this.mayRetry()) {
      this.load(this.position())
    }
  }

  /**
   * Counts a restart after the connection or the session was lost, and says
   * whether there have been too many. They're forgiven by a quiet spell, not by
   * starting to play: a stream that plays briefly and breaks each time, or two
   * players ending each other's sessions, would otherwise restart forever.
   */
  private mayRetry(): boolean {
    const now = Date.now()
    if (now - this.lastRetryAt > RETRIES_FORGIVEN_AFTER_MS) {
      this.retries = 0
    }
    if (this.retries >= NETWORK_RETRIES) {
      return false
    }
    this.retries += 1
    this.lastRetryAt = now
    return true
  }

  /**
   * Reports pausing and playing as they happen. Not before the stream has
   * started, when the video may not be at its start position yet.
   */
  private reportChange = () => {
    if (this.started && this.reported !== (this.paused() ? 'paused' : 'playing')) {
      this.report()
    }
  }

  private convertedUntil() {
    const { seekable } = this.options.video
    return seekable.length > 0 ? seekable.end(seekable.length - 1) : 0
  }

  private cancelPendingSeek() {
    window.clearTimeout(this.seekTimer)
    this.seekTarget = null
  }

  private stopServerSide(plan: PlayPlan | null) {
    if (plan) {
      this.options.api.stop(plan.session_id).catch(() => undefined)
    }
  }

  private load(at?: number) {
    const { api, itemId, onChange } = this.options
    const request = ++this.request
    this.saveDelay()
    // This one goes where the seek was going.
    window.clearTimeout(this.seekTimer)
    this.requesting = true
    this.options.onStep?.('asked')
    this.loading = true
    onChange()
    const choice = { ...this.choice }
    if (this.options.qualityLimit) {
      choice.quality_limit = this.options.qualityLimit
    }
    const wanted = () => request === this.request
    const ask = () => requestPlan(api, itemId, this.plan, choice, this.caps, at, wanted)
    // Left, or overtaken, while the delay was saved: there's nothing to ask for.
    const asking = this.savingDelay ? this.savingDelay.then(() => (wanted() ? ask() : null)) : ask()
    asking.then(
      (plan) => {
        if (!plan) {
          return
        }
        if (!wanted()) {
          // Overtaken by a later request. A new plan of the same session is
          // the server's to replace; a new session is ours to end.
          if (plan.session_id !== this.plan?.session_id) {
            this.stopServerSide(plan)
          }
          return
        }
        this.attach(plan, choice)
      },
      (err: Error) => {
        if (wanted()) {
          this.requesting = false
          this.loading = false
          this.seekTarget = null
          this.error = err.message
          this.broke = false
          onChange()
        }
      },
    )
  }

  /**
   * The subtitles to show with `plan`: its own, unless others were picked while
   * it was on its way. Picking text ones, or none, doesn't ask for another plan.
   */
  private subtitleFor(plan: PlayPlan, asked: PlayChoice): string {
    const picked = this.choice.subtitle
    const here =
      picked === NO_SUBTITLES ||
      (plan.version.file_id === this.plan?.version.file_id &&
        plan.subtitles.some((s) => s.id === picked))
    if (picked && picked !== asked.subtitle && here) {
      return picked
    }
    return plan.subtitle ?? NO_SUBTITLES
  }

  /** Plays `plan`, the answer to asking for `asked`. */
  private attach(plan: PlayPlan, asked: PlayChoice) {
    const { video, loadHls, hlsConfig, onPlayer, fileUrl, playlistUrl, onChange } = this.options
    this.options.onStep?.('planned')
    this.unwatch()
    this.detach()
    if (this.plan && this.plan.session_id !== plan.session_id) {
      this.stopServerSide(this.plan)
    }
    this.requesting = false
    // Later plans may have been made before a change to it was saved.
    if (this.plan?.session_id !== plan.session_id) {
      this.forTitle = plan.tracks_for_title
    }
    const subtitle = this.subtitleFor(plan, asked)
    this.plan = plan
    this.choice = {
      ...this.choice,
      file_id: plan.version.file_id,
      audio_stream: plan.audio_stream,
      subtitle,
    }
    this.lastPosition = plan.start_seconds
    this.seekTarget = null
    this.error = null
    this.started = false
    this.detach = attachStream(video, plan, {
      loadHls,
      hlsConfig,
      onPlayer,
      fileUrl,
      playlistUrl,
      onFatal: (message, cause) => this.onFatal(message, cause),
    })
    this.unwatch = watchForPicture(
      video,
      () => this.onStarted(),
      () => this.onDecodeFailed(`no picture after ${NO_PICTURE_SECONDS} seconds`),
    )
    this.loading = false
    onChange()
  }

  private onStarted() {
    this.started = true
    this.options.remember(this.unproven)
    this.unproven = []
    this.reportChange()
  }

  private onFatal(message: string, cause: 'network' | 'decode') {
    if (cause === 'decode') {
      this.onDecodeFailed(message)
      return
    }
    if (this.mayRetry()) {
      // A stream that ended on the server (idle too long) restarts where it was.
      this.load(this.position())
    } else {
      this.giveUp(message)
    }
  }

  private onDecodeFailed(message: string) {
    const failure = this.plan && nextFailure(this.plan, this.caps)
    if (!failure) {
      this.giveUp(message)
      return
    }
    this.caps = without(this.caps, failure)
    // Something that broke partway through a file says little about the device.
    if (!this.started) {
      this.unproven.push(failure)
    }
    this.load(this.position())
  }

  private giveUp(message: string) {
    this.error = message
    this.broke = true
    this.options.onChange()
  }

  /** For direct play, the video reports errors itself. */
  videoFailed() {
    const code = this.options.video.error?.code
    if (this.plan?.mode === 'direct' && code) {
      // MEDIA_ERR_NETWORK; the constant isn't there on every old engine.
      this.onFatal('the file could not be read', code === 2 ? 'network' : 'decode')
    }
  }
}
