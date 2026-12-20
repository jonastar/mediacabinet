import { useState } from 'react'
import {
  clientCaps,
  deviceSettings,
  forgetFailure,
  rememberedFailures,
  saveDeviceSettings,
} from '../core/caps'
import {
  playbackGroups,
  turned,
  type DeviceSettings,
  type OptionState,
  type PlaybackOption,
} from '../core/settings'
import styles from './Settings.module.css'

const NOTES: Partial<Record<OptionState, string>> = {
  always: 'always available',
  unsupported: 'not in this browser',
  failed: "didn't play here, tick to try again",
}

const TITLES: Partial<Record<OptionState, string>> = {
  always: 'Everything can be converted to this, so it stays on.',
  unsupported: "This browser can't play it, so the server converts it.",
}

/**
 * Every format the apps know, with what this browser plays ticked, each of
 * which can be turned off so the server converts it instead. Kept in this
 * browser only.
 */
export function DevicePlayback() {
  const [settings, setSettings] = useState(deviceSettings)
  const [failures, setFailures] = useState(rememberedFailures)

  const update = (next: DeviceSettings) => {
    saveDeviceSettings(next)
    setSettings(next)
  }

  const change = (option: PlaybackOption, on: boolean) => {
    if (option.state === 'failed') {
      forgetFailure(option.item)
      setFailures(rememberedFailures())
    }
    update(turned(settings, option.item, on))
  }

  return (
    <section className={styles.panel} aria-labelledby="device-playback">
      <h2 id="device-playback">Playback on this device</h2>
      <p className={styles.muted}>
        What this browser can play. If something plays badly here, such as video that stutters or
        colours that look wrong, untick it and the server converts it instead. These settings are
        kept in this browser only and apply from the next video you start.
      </p>
      {playbackGroups(clientCaps(), settings, failures).map((group) => (
        <fieldset key={group.title} className={styles.types}>
          <legend>{group.title}</legend>
          {group.options.map((option) => {
            const note = NOTES[option.state]
            return (
              <label
                key={option.item.value}
                className={
                  option.state === 'unsupported' ? `${styles.check} ${styles.muted}` : styles.check
                }
                title={TITLES[option.state]}
              >
                <input
                  type="checkbox"
                  checked={option.state === 'on' || option.state === 'always'}
                  disabled={option.state === 'always' || option.state === 'unsupported'}
                  onChange={(e) => change(option, e.target.checked)}
                />
                {note ? `${option.name} (${note})` : option.name}
              </label>
            )
          })}
        </fieldset>
      ))}
      <label className={styles.check}>
        <input
          type="checkbox"
          checked={settings.stereo}
          onChange={(e) => update({ ...settings, stereo: e.target.checked })}
        />
        Convert surround sound to stereo
      </label>
    </section>
  )
}
