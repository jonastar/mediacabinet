import { useState } from 'react'
import { api, type Measurement, type Transcoding } from '../../api/client'
import { useApi } from '../../api/useApi'
import { Link } from '../../components/Link'
import { Failed, Loading } from '../../components/Status'
import { codecName } from '../../core/labels'
import { LOCALE } from '../../core/locale'
import { usePoll } from '../../lib/poll'
import { ManageFrame, Pill, SectionCard } from './ui'
import ui from './ui.module.css'

const TONEMAPPERS: Record<string, string> = {
  libplacebo: 'On the GPU (libplacebo)',
  tonemapx: 'On the CPU (tonemapx)',
  zscale: 'On the CPU (zscale, the slowest)',
}

/** A choice of hardware, with what's in use under it. */
function Choice({
  label,
  value,
  options,
  fromEnv,
  disabledWhy,
  inUse,
  onChange,
}: {
  label: string
  value: string
  options: { value: string; label: string }[]
  /** The variable that decides it, when set. */
  fromEnv?: string
  /** Why it can't be changed now, besides the environment. */
  disabledWhy?: string
  inUse: string
  onChange: (value: string) => void
}) {
  const why = fromEnv ? `Set by ${fromEnv}` : disabledWhy
  return (
    <label className={ui.field} title={why}>
      {label}
      <select
        className={ui.select}
        value={value}
        disabled={!!why}
        onChange={(e) => onChange(e.target.value)}
      >
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
      <span className={ui.muted}>
        {inUse}
        {why && `. ${why}.`}
      </span>
    </label>
  )
}

/**
 * The encoder, tone mapper and GPU decoding: found by trying each, or picked
 * here, which tests it before saving.
 */
function Setup({ data, onSaved }: { data: Transcoding; onSaved: () => void }) {
  const s = data.settings
  const [encoder, setEncoder] = useState(s.encoder)
  const [tonemapper, setTonemapper] = useState(s.tonemapper)
  const [gpuDecode, setGpuDecode] = useState(s.gpu_decode)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [saved, setSaved] = useState(false)
  const dirty = encoder !== s.encoder || tonemapper !== s.tonemapper || gpuDecode !== s.gpu_decode
  const submit = async () => {
    setBusy(true)
    setError(null)
    setSaved(false)
    try {
      await api.updateTranscoding({
        encoder: s.encoder_from_env ? undefined : encoder,
        tonemapper: s.tonemapper_from_env ? undefined : tonemapper,
        gpu_decode: gpuDecode,
      })
      setSaved(true)
      onSaved()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }
  const tonemapperInUse = TONEMAPPERS[data.tonemapper] ?? data.tonemapper
  const onGpu = data.tonemapper === 'libplacebo'
  return (
    <SectionCard
      id="setup"
      title="Hardware"
      description="Automatic tries each when the server starts and uses the fastest that works, falling back to the CPU. Picking one tests it before saving. A stream that fails to start is tried again with less on the GPU."
      aside={saved && !dirty ? <Pill tone="green">Saved</Pill> : null}
    >
      <form
        className={ui.section}
        onSubmit={(e) => {
          e.preventDefault()
          submit()
        }}
      >
        <Choice
          label="Encoder"
          value={encoder}
          options={s.encoder_options}
          fromEnv={s.encoder_from_env ? 'CABINET_HWACCEL' : undefined}
          inUse={`In use: ${data.encoder_name}${data.encoder_auto ? ', found automatically' : ''}`}
          onChange={setEncoder}
        />
        <Choice
          label="HDR tone mapping"
          value={tonemapper}
          options={s.tonemapper_options}
          fromEnv={s.tonemapper_from_env ? 'CABINET_TONEMAP' : undefined}
          inUse={`In use: ${tonemapperInUse}${data.gpu ? `, on ${data.gpu}` : ''}`}
          onChange={setTonemapper}
        />
        <Choice
          label="Decoding HDR video"
          value={gpuDecode ? 'gpu' : 'cpu'}
          options={[
            { value: 'gpu', label: 'On the GPU, where it can' },
            { value: 'cpu', label: 'On the CPU' },
          ]}
          disabledWhy={onGpu ? undefined : 'Only when tone mapping on the GPU'}
          inUse={
            data.gpu_decode.length
              ? `The GPU decodes ${data.gpu_decode.map(codecName).join(', ')}; other codecs on the CPU`
              : 'On the CPU'
          }
          onChange={(v) => setGpuDecode(v === 'gpu')}
        />
        {error && (
          <p className={ui.error} role="alert">
            {error}
          </p>
        )}
        <div className={ui.cardFooter}>
          <button
            type="submit"
            className={`${ui.button} ${ui.primary}`}
            disabled={busy || (!dirty && !error)}
          >
            {busy ? 'Testing…' : 'Test and save'}
          </button>
        </div>
      </form>
    </SectionCard>
  )
}

/** Reloads every two seconds; rendered only while measuring. */
function Poll({ reload }: { reload: () => void }) {
  usePoll(reload, 2000)
  return null
}

const speed = (x: number) => `${x.toLocaleString(LOCALE, { maximumFractionDigits: 1 })}×`

function Row({ m, needed }: { m: Measurement; needed: number }) {
  return (
    <tr>
      <td>{m.class_name}</td>
      <td>{m.preset_label}</td>
      <td title={m.file_name ?? undefined}>{speed(m.speed)}</td>
      <td>
        {!m.current ? (
          <Pill tone="grey" title="Measured with another ffmpeg or encoder">
            Out of date
          </Pill>
        ) : m.sustained ? (
          <Pill tone="green">Offered</Pill>
        ) : (
          <Pill tone="amber" title={`Needs ${speed(needed)} real time`}>
            Too slow
          </Pill>
        )}
      </td>
    </tr>
  )
}

function Speeds({ data, onRun }: { data: Transcoding; onRun: () => void }) {
  const [error, setError] = useState<string | null>(null)
  const running = data.running
  const run = async () => {
    setError(null)
    try {
      await api.runTasks('transcode_benchmark')
      onRun()
    } catch (e) {
      setError((e as Error).message)
    }
  }
  const progress = running?.total ? ` · ${running.done} of ${running.total}` : ''
  return (
    <SectionCard
      id="speed"
      title="Speed"
      description={
        <>
          How fast this server converts each kind of file to each quality, as a multiple of real
          time. Qualities under {speed(data.sustained_speed)} aren't offered in the player, and when
          a file has to be converted, playback starts at the best quality that keeps up.
        </>
      }
      aside={
        running ? (
          <Link to={`/manage/tasks/${running.task_id}`} className={ui.button}>
            Measuring{progress}
          </Link>
        ) : (
          <button type="button" className={ui.button} onClick={run}>
            Test performance
          </button>
        )
      }
    >
      {running && <Poll reload={onRun} />}
      {error && <p className={ui.error}>{error}</p>}
      {data.unmeasured.length > 0 && !running && (
        <p className={ui.muted}>
          Not measured yet: {data.unmeasured.join(', ')}. Every quality is offered for these until
          they are.
        </p>
      )}
      {data.measurements.length === 0 ? (
        <p className={ui.muted}>
          Nothing measured yet. Files smaller than 1080p aren't measured: any server keeps up with
          them.
        </p>
      ) : (
        <div className={ui.tableWrap}>
          <table className={ui.table}>
            <thead>
              <tr>
                <th scope="col">File</th>
                <th scope="col">Converted to</th>
                <th scope="col">Speed</th>
                <th scope="col">
                  <span className="visually-hidden">In the player</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {data.measurements.map((m) => (
                <Row key={`${m.class}-${m.preset}`} m={m} needed={data.sustained_speed} />
              ))}
            </tbody>
          </table>
        </div>
      )}
    </SectionCard>
  )
}

/** Manage → Transcoding: what converts, and how fast. */
export function TranscodingPage() {
  const info = useApi('transcoding', api.transcoding)
  if (info.error) {
    return <Failed error={info.error} onRetry={info.reload} />
  }
  const data = info.data
  return (
    <ManageFrame title="Transcoding" subtitle="Converting files the player can't play as they are.">
      {data ? (
        <>
          <Setup data={data} onSaved={info.reload} />
          <Speeds data={data} onRun={info.reload} />
        </>
      ) : (
        <Loading />
      )}
    </ManageFrame>
  )
}
