import { useState } from 'preact/hooks'
import {
  clientCaps,
  deviceSettings,
  forgetFailure,
  rememberedFailures,
  saveDeviceSettings,
} from '@core/caps'
import {
  playbackGroups,
  turned,
  type DeviceSettings,
  type OptionState,
  type PlaybackOption,
} from '@core/settings'
import { hosted } from '../api'
import { useInitialFocus } from '../focus'
import { InfoIcon, LockIcon, PlayIcon } from '../icons'
import { About } from './About'

type Section = 'playback' | 'about'

const STATUS: Record<OptionState, string> = {
  on: 'On',
  off: 'Off, the server converts it',
  always: 'Always available',
  unsupported: 'Not supported here',
  failed: "Didn't play here. Turn on to try again",
}

/** A setting as a row: its name, its state in words, and a switch. */
function Row({
  name,
  dataKey,
  state,
  status = STATUS[state],
  onToggle,
}: {
  name: string
  dataKey: string
  state: OptionState
  /** In place of the words for a format's state. */
  status?: string
  onToggle: () => void
}) {
  let control = <span className={state === 'on' ? 'switch on' : 'switch'} />
  if (state === 'always') {
    control = (
      <span className="switch locked">
        <LockIcon />
      </span>
    )
  } else if (state === 'unsupported') {
    control = <span className="switch-space" />
  }
  return (
    <button
      className={`setting-row ${state}`}
      data-key={dataKey}
      aria-pressed={state === 'on' || state === 'always'}
      disabled={state === 'always' || state === 'unsupported'}
      onClick={onToggle}
    >
      <span className="setting-name">{name}</span>
      <span className="setting-status">{status}</span>
      {control}
    </button>
  )
}

/**
 * Every format the apps know, with what this TV plays, each of which can be
 * turned off so the server converts it instead: for hardware that plays
 * something badly.
 */
function Playback({ here }: { here: string }) {
  const [settings, setSettings] = useState(deviceSettings)
  const [failures, setFailures] = useState(rememberedFailures)

  const update = (next: DeviceSettings) => {
    saveDeviceSettings(next)
    setSettings(next)
  }
  const toggle = (option: PlaybackOption) => {
    if (option.state === 'failed') {
      forgetFailure(option.item)
      setFailures(rememberedFailures())
    }
    update(turned(settings, option.item, option.state !== 'on'))
  }

  return (
    <>
      <h2>Playback</h2>
      <p className="muted">
        Everything the app can play, and what {here} can do. Turn off what plays badly here and the
        server converts it instead. This applies from the next video.
      </p>
      {playbackGroups(clientCaps(), settings, failures).map((group) => (
        <section key={group.title}>
          <h3>{group.title}</h3>
          {group.options.map((option) => (
            <Row
              key={option.item.value}
              name={option.name}
              dataKey={`setting-${option.item.kind}-${option.item.value}`}
              state={option.state}
              onToggle={() => toggle(option)}
            />
          ))}
        </section>
      ))}
      <section>
        <h3>Sound</h3>
        <Row
          name="Convert surround sound to stereo"
          dataKey="setting-stereo"
          state={settings.stereo ? 'on' : 'off'}
          status={settings.stereo ? 'On' : 'Off'}
          onToggle={() => update({ ...settings, stereo: !settings.stereo })}
        />
      </section>
    </>
  )
}

/**
 * Settings for this TV: a menu of sections on the left, the one focused shown
 * on the right. Close is there as well as Back, which not everyone thinks of.
 */
export function Settings({ onClose }: { onClose: () => void }) {
  const [section, setSection] = useState<Section>('playback')
  useInitialFocus('ready')
  const here = hosted ? 'this browser' : 'this TV'

  const item = (key: Section, label: string, icon: preact.JSX.Element) => (
    <button
      className={key === section ? 'current' : ''}
      data-key={`settings-${key}`}
      data-first={key === 'playback' ? '' : undefined}
      data-default={key === section ? '' : undefined}
      onFocus={() => setSection(key)}
      onClick={() => setSection(key)}
    >
      {icon}
      {label}
    </button>
  )

  return (
    <main className="settings-screen">
      <nav className="settings-menu" data-rail="settings-menu">
        <h1>Settings</h1>
        {item('playback', 'Playback', <PlayIcon />)}
        {item('about', hosted ? 'About this browser' : 'About this TV', <InfoIcon />)}
        <span className="menu-end" />
        <p className="muted">Settings here are for {here} only.</p>
        <button data-key="settings-close" onClick={onClose}>
          Close
        </button>
      </nav>
      <div className="settings-pane">
        {section === 'playback' ? (
          <Playback here={here} />
        ) : (
          <About title={hosted ? 'About this browser' : 'About this TV'} />
        )}
      </div>
    </main>
  )
}
