import type { PlayChoice, PlayPlan } from '../../api/client'
import { Option } from './Option'
import { RememberForShow } from './RememberForShow'
import { audioDetail, audioName } from '../../core/trackLabels'
import styles from './Player.module.css'

/** The audio tracks, a single one shown picked like any other. */
export function AudioMenu({
  plan,
  choice,
  onChange,
}: {
  plan: PlayPlan
  choice: PlayChoice
  onChange: (next: PlayChoice) => void
}) {
  return (
    <div className={`${styles.menu} ${styles.menuAudio}`} role="menu" aria-label="Audio">
      <div className={styles.menuCol} role="group" aria-label="Audio">
        <div className={styles.menuLabel}>Audio</div>
        {plan.version.audio.map((track, i) => (
          <Option
            key={track.index}
            selected={track.index === plan.audio_stream}
            label={audioName(track, i)}
            detail={audioDetail(track)}
            onSelect={() => onChange({ ...choice, audio_stream: track.index })}
          />
        ))}
      </div>
      <div className={styles.menuFooter}>
        <RememberForShow />
      </div>
    </div>
  )
}
