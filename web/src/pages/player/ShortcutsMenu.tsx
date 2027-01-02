import { ChevronLeft } from './icons'
import styles from './Player.module.css'

/** The player's keys, opened from Settings or with `?`. */
export function ShortcutsMenu({
  episodes,
  chapters,
  onBack,
}: {
  episodes: boolean
  chapters: boolean
  onBack: () => void
}) {
  const keys: [string[], string][] = [
    [['Space', 'K'], 'Play or pause'],
    [['←'], 'Back 10 seconds'],
    [['→'], 'Forward 30 seconds'],
    ...(chapters ? [[['Shift', '←', '→'], 'Previous or next chapter'] as [string[], string]] : []),
    [['↑', '↓'], 'Volume up or down'],
    [['M'], 'Mute'],
    [['F'], 'Full screen'],
    [['C'], 'Subtitles'],
    [['G', 'H'], 'Subtitles 0.1 s earlier or later'],
    [['Shift', 'G', 'H'], 'Subtitles 1 s earlier or later'],
    ...(episodes ? [[['E'], 'Episodes'] as [string[], string]] : []),
    [['I'], 'Playback info'],
    [['?'], 'These shortcuts'],
    [['Esc'], 'Close a menu'],
  ]
  return (
    <div
      className={`${styles.menu} ${styles.menuSettings}`}
      role="menu"
      aria-label="Keyboard shortcuts"
    >
      <button
        type="button"
        className={`${styles.setting} ${styles.settingStart}`}
        role="menuitem"
        onClick={onBack}
      >
        <ChevronLeft />
        Keyboard shortcuts
      </button>
      <div className={styles.sep} />
      <dl className={styles.shortcuts}>
        {keys.map(([combo, action]) => (
          <div key={action}>
            <dt>{action}</dt>
            <dd>
              {combo.map((k) => (
                <kbd key={k}>{k}</kbd>
              ))}
            </dd>
          </div>
        ))}
      </dl>
    </div>
  )
}
