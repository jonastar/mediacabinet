import type { Ref } from 'preact'
import { chapterName, type Chapter } from '@core/chapters'
import { channelLayout, clock, codecName, QUALITIES, resolution, versionLabel } from '@core/labels'
import { audioName, rememberLabel, subtitleName } from '@core/trackLabels'
import { delayLabel, NO_SUBTITLES, type PlayChoice } from '@core/tracks'
import type { PlayPlan, Version } from '../api'
import { CheckIcon } from '../icons'

/** How far one press moves the subtitles. */
export const DELAY_STEP_MS = 100

/** The lists the player's chips open. */
export type Menu = 'chapters' | 'quality' | 'audio' | 'subtitles'

export const MODES: Record<PlayPlan['mode'], string> = {
  direct: 'Playing the file directly',
  remux: 'Repackaging for this TV',
  transcode: 'Converting for this TV',
}

interface Entry {
  key: string
  label: string
  /** Grey text after the label, such as `SDH`. */
  note?: string | null
  selected: boolean
  pick: () => void
  /** Left and right, or clicks on − and +, change it by this many steps. */
  adjust?: (steps: number) => void
}

interface Group {
  /** None for what goes with the lists above it. */
  title?: string
  entries: Entry[]
  /** Text under the entries, which can't take focus. */
  notes?: string[]
}

/**
 * The server's quality menu, or plain heights from a server older than presets.
 * What the server can't convert smoothly is left out, rather than shown
 * disabled where the remote would stop on it.
 */
function qualityEntries(
  plan: PlayPlan,
  choice: PlayChoice,
  onChoose: (next: PlayChoice) => void,
): Entry[] {
  const own = plan.version.height ? resolution(plan.version.height, plan.version.width) : ''
  if (plan.qualities) {
    const offered = plan.qualities.filter((q) => !q.unavailable || q.id === plan.quality)
    return offered.map((q) => ({
      key: q.id,
      label: q.label,
      note: q.id === 'original' ? own : undefined,
      selected: plan.quality === q.id,
      pick: () => onChoose({ ...choice, quality: q.id, max_height: null }),
    }))
  }
  return QUALITIES.filter(([height]) => height === null || (plan.version.height ?? 0) > height).map(
    ([height, label]) => ({
      key: String(height),
      label,
      note: height === null ? own : undefined,
      selected: (choice.max_height ?? null) === height,
      pick: () => onChoose({ ...choice, quality: null, max_height: height }),
    }),
  )
}

function groups(
  menu: Menu,
  props: {
    plan: PlayPlan
    versions: Version[]
    choice: PlayChoice
    chapters: Chapter[]
    chapter: number
    onChoose: (next: PlayChoice) => void
    onChapter: (seconds: number) => void
    forTitle: boolean
    onForTitle: (on: boolean) => void
    delay: number | null
    onDelay: (ms: number) => void
  },
): Group[] {
  const { plan, versions, choice, chapters, chapter, onChoose, onChapter } = props
  const remember: Group = {
    entries: [
      {
        key: 'remember',
        label: rememberLabel(plan),
        selected: props.forTitle,
        pick: () => props.onForTitle(!props.forTitle),
      },
    ],
  }
  const { delay, onDelay } = props
  const offset: Group[] =
    delay === null
      ? []
      : [
          {
            title: 'Offset',
            entries: [
              {
                key: 'offset',
                label: delayLabel(delay),
                note: delay === 0 ? null : 'OK for 0',
                selected: false,
                pick: () => onDelay(0),
                adjust: (steps) => onDelay(delay + steps * DELAY_STEP_MS),
              },
            ],
          },
        ]
  const version = plan.version
  switch (menu) {
    case 'chapters':
      return [
        {
          title: 'Chapters',
          entries: chapters.map((c, i) => ({
            key: String(c.start_seconds),
            label: chapterName(chapters, i),
            note: clock(c.start_seconds),
            selected: i === chapter,
            pick: () => onChapter(c.start_seconds),
          })),
        },
      ]
    case 'audio': {
      const tracks: Group[] = [
        {
          title: 'Audio',
          entries: version.audio.map((track, i) => ({
            key: String(track.index),
            label: audioName(track, i),
            note: [channelLayout(track.channels), codecName(track.codec)]
              .filter(Boolean)
              .join(' · '),
            selected: track.index === plan.audio_stream,
            pick: () => onChoose({ ...choice, audio_stream: track.index }),
          })),
        },
      ]
      // A server older than this menu sends none.
      const qualities = plan.audio_qualities ?? []
      if (qualities.length < 2) {
        return tracks.concat(remember)
      }
      const quality: Group = {
        title: 'Audio quality',
        entries: qualities.map((q) => ({
          key: `quality-${q.id}`,
          label: q.label,
          selected: q.id === plan.audio_quality,
          pick: () => onChoose({ ...choice, audio_quality: q.id }),
        })),
      }
      return tracks.concat(quality, remember)
    }
    case 'subtitles':
      return [
        {
          title: 'Subtitles',
          entries: [
            {
              key: 'off',
              label: 'Off',
              selected: choice.subtitle === NO_SUBTITLES,
              pick: () => onChoose({ ...choice, subtitle: NO_SUBTITLES }),
            },
            ...version.subtitles.map((track, i) => ({
              key: track.id,
              label: subtitleName(track, i),
              note: [
                track.forced && 'Forced',
                track.hearing_impaired && 'SDH',
                !track.text && 'Picture',
              ]
                .filter(Boolean)
                .join(' · '),
              selected: choice.subtitle === track.id,
              pick: () => onChoose({ ...choice, subtitle: track.id }),
            })),
          ],
        },
        ...offset,
        remember,
      ]
    default: {
      const quality: Group = {
        title: 'Quality',
        entries: qualityEntries(plan, choice, onChoose),
        notes: [`${MODES[plan.mode]}.`, ...plan.reasons],
      }
      if (versions.length < 2) {
        return [quality]
      }
      return [
        {
          title: 'Version',
          entries: versions.map((option) => ({
            key: String(option.file_id),
            label: versionLabel(option),
            selected: option.file_id === version.file_id,
            // Tracks differ between files; start from the new file's defaults.
            pick: () =>
              onChoose({
                file_id: option.file_id,
                quality: choice.quality,
                max_height: choice.max_height,
                audio_quality: choice.audio_quality,
              }),
          })),
        },
        quality,
      ]
    }
  }
}

/**
 * The list a chip opens, just above it, with a tick on what's in use, which is
 * where focus starts. Up and down move in it; the player handles those keys, so
 * focus can't wander out to the controls behind it.
 */
export function PlayerMenu({
  menu,
  listRef,
  ...props
}: {
  menu: Menu
  listRef: Ref<HTMLDivElement>
  plan: PlayPlan
  versions: Version[]
  choice: PlayChoice
  chapters: Chapter[]
  chapter: number
  onChoose: (next: PlayChoice) => void
  onChapter: (seconds: number) => void
  /** Tracks are remembered for this show or movie, not for its library. */
  forTitle: boolean
  onForTitle: (on: boolean) => void
  /** How much later the subtitles are shown, in milliseconds; none when they can't be moved. */
  delay: number | null
  onDelay: (ms: number) => void
}) {
  const shown = groups(menu, props)
  const sign = (entry: Entry, text: string, steps: number) => (
    <span
      className="option-step"
      aria-hidden="true"
      onClick={(event: MouseEvent) => {
        event.stopPropagation()
        entry.adjust?.(steps)
      }}
    >
      {text}
    </span>
  )
  const all = shown.reduce<Entry[]>((list, group) => list.concat(group.entries), [])
  const first = all.filter((entry) => entry.selected)[0] ?? all[0]
  return (
    <div
      className={menu === 'chapters' ? 'chip-menu left' : 'chip-menu'}
      ref={listRef}
      role="listbox"
    >
      {shown.map((group) => (
        <div key={group.title ?? 'more'} className="chip-menu-group">
          {group.title && <h2>{group.title}</h2>}
          {group.entries.map((entry) => (
            <button
              key={entry.key}
              role="option"
              aria-selected={entry.selected}
              className={entry.selected ? 'option selected' : 'option'}
              data-first={entry === first ? '' : undefined}
              data-adjust={entry.adjust ? '' : undefined}
              onClick={entry.pick}
            >
              {entry.adjust ? (
                <>
                  {sign(entry, '−', -1)}
                  <span className="option-value">{entry.label}</span>
                  {sign(entry, '+', 1)}
                </>
              ) : (
                <>
                  <span className="option-tick">{entry.selected && <CheckIcon />}</span>
                  {entry.label}
                </>
              )}
              {entry.note && <span className="option-note">{entry.note}</span>}
            </button>
          ))}
          {group.notes?.map((note) => (
            <p key={note} className="how-playing">
              {note}
            </p>
          ))}
        </div>
      ))}
    </div>
  )
}
