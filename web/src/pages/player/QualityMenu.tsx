import type { PlayChoice, PlayPlan, Version } from '../../api/client'
import { codecName, MODE_NAMES, QUALITIES, resolution, versionLabel } from '../../core/labels'
import { Option } from './Option'
import styles from './Player.module.css'

/** What the server is doing, for the menu's footer. */
function status(plan: PlayPlan): { title: string; detail: string } {
  if (plan.mode === 'direct') {
    return { title: MODE_NAMES.direct, detail: 'Your browser plays the file as it is' }
  }
  const encoder = plan.encoder === 'software' ? 'in software' : `on the GPU (${plan.encoder})`
  const why = plan.reasons.join(' · ')
  if (plan.mode === 'remux') {
    return { title: MODE_NAMES.remux, detail: why || 'Sent in a container this browser plays' }
  }
  return { title: `${MODE_NAMES.transcode} ${encoder}`, detail: why || 'Uses more of the server' }
}

/** Picking a version and quality, and what the server does to send it. */
export function QualityMenu({
  plan,
  versions,
  choice,
  onChange,
}: {
  plan: PlayPlan
  versions: Version[]
  choice: PlayChoice
  onChange: (next: PlayChoice) => void
}) {
  const v = plan.version
  const { title, detail } = status(plan)
  const original = [resolution(v.height), codecName(v.video_codec), 'no conversion']
    .filter(Boolean)
    .join(' · ')
  return (
    <div className={`${styles.menu} ${styles.menuQuality}`} role="menu" aria-label="Quality">
      {versions.length > 1 && (
        <div className={styles.menuCol} role="group" aria-label="Version">
          <div className={styles.menuLabel}>Version</div>
          {versions.map((option) => (
            <Option
              key={option.file_id}
              selected={option.file_id === v.file_id}
              label={versionLabel(option)}
              detail={option.file_name}
              // Tracks differ between files; start from the new file's defaults.
              onSelect={() => onChange({ file_id: option.file_id, max_height: choice.max_height })}
            />
          ))}
        </div>
      )}
      <div className={styles.menuCol} role="group" aria-label="Quality">
        <div className={styles.menuLabel}>Quality</div>
        {QUALITIES.filter(([h]) => h === null || (v.height ?? 0) > h).map(([height, label]) => (
          <Option
            key={label}
            selected={(choice.max_height ?? null) === height}
            label={label}
            detail={height === null ? original : 'Converted by the server'}
            onSelect={() => onChange({ ...choice, max_height: height })}
          />
        ))}
      </div>
      <div className={styles.menuStatus}>
        <span
          className={styles.dot}
          data-tone={plan.mode === 'transcode' ? 'warn' : undefined}
          aria-hidden="true"
        />
        <span>
          <b>{title}</b>
          <small>{detail}</small>
        </span>
      </div>
    </div>
  )
}
