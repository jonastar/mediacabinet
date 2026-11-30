import type { PlayChoice, PlayPlan } from '../../api/client'
import { Pen } from './icons'
import { Option } from './Option'
import { audioDetail, audioName, subtitleDetail, subtitleName } from './trackLabels'
import styles from './Player.module.css'

/**
 * Audio and subtitles in one menu, a column each, because they affect each
 * other: a picture subtitle has to be burned in, which means converting.
 */
export function TracksMenu({
  plan,
  choice,
  onChange,
}: {
  plan: PlayPlan
  choice: PlayChoice
  onChange: (next: PlayChoice) => void
}) {
  const v = plan.version
  return (
    <div
      className={`${styles.menu} ${styles.menuTracks}`}
      role="menu"
      aria-label="Audio and subtitles"
    >
      <div className={styles.menuCols}>
        <div className={styles.menuCol} role="group" aria-label="Audio">
          <div className={styles.menuLabel}>Audio</div>
          {v.audio.length > 1 ? (
            v.audio.map((track, i) => (
              <Option
                key={track.index}
                selected={track.index === plan.audio_stream}
                label={audioName(track, i)}
                detail={audioDetail(track)}
                onSelect={() => onChange({ ...choice, audio_stream: track.index })}
              />
            ))
          ) : (
            <p className={styles.menuNote}>
              {v.audio.length === 1
                ? `Only one track: ${[audioName(v.audio[0], 0), audioDetail(v.audio[0])].filter(Boolean).join(' · ')}`
                : 'No audio'}
            </p>
          )}
        </div>
        <div className={styles.menuCol} role="group" aria-label="Subtitles">
          <div className={styles.menuLabel}>Subtitles</div>
          <Option
            selected={!choice.subtitle}
            label="Off"
            onSelect={() => onChange({ ...choice, subtitle: null })}
          />
          {v.subtitles.map((track, i) => (
            <Option
              key={track.id}
              selected={choice.subtitle === track.id}
              label={subtitleName(track, i)}
              detail={subtitleDetail(track)}
              onSelect={() => onChange({ ...choice, subtitle: track.id })}
            />
          ))}
        </div>
      </div>
      <div className={styles.menuFooter}>
        <button
          type="button"
          className={styles.remember}
          role="menuitemcheckbox"
          aria-checked={false}
          disabled
          title="Not built yet"
        >
          <span className={styles.checkbox} aria-hidden="true" />
          Remember for this show
        </button>
        <button type="button" className={styles.menuLink} disabled title="Not built yet">
          <Pen />
          Edit subtitles
        </button>
      </div>
    </div>
  )
}
