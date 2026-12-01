import { useState } from 'react'
import { api, type Measurement, type Transcoding } from '../../api/client'
import { useApi } from '../../api/useApi'
import { Link } from '../../components/Link'
import { Failed, Loading } from '../../components/Status'
import { codecName } from '../../core/labels'
import { LOCALE } from '../../core/locale'
import { usePoll } from '../../lib/poll'
import { ManageFrame, Pill, SectionCard } from './ui'
import styles from './Transcoding.module.css'
import ui from './ui.module.css'

const TONEMAPPERS: Record<string, string> = {
  libplacebo: 'On the GPU (libplacebo)',
  tonemapx: 'On the CPU (tonemapx)',
  zscale: 'On the CPU (zscale, the slowest)',
}

/** The encoder, tone mapper and GPU found at startup. */
function Setup({ data }: { data: Transcoding }) {
  const rows: [string, string, string?][] = [
    [
      'Encoder',
      data.encoder_name,
      data.encoder_auto
        ? 'Found by trying each; CABINET_HWACCEL picks one'
        : 'Set with CABINET_HWACCEL',
    ],
    [
      'HDR tone mapping',
      TONEMAPPERS[data.tonemapper] ?? data.tonemapper,
      'CABINET_TONEMAP picks one',
    ],
  ]
  if (data.gpu) {
    rows.push([
      'GPU',
      data.gpu,
      data.gpu_decode.length
        ? `Also decodes HDR video in ${data.gpu_decode.map(codecName).join(', ')}`
        : undefined,
    ])
  }
  return (
    <SectionCard
      id="setup"
      title="Hardware"
      description="Checked each time the server starts, falling back to the CPU for what doesn't work. A stream that fails to start is tried again with less on the GPU."
    >
      <div className={ui.tableWrap}>
        <table className={`${ui.table} ${styles.facts}`}>
          <tbody>
            {rows.map(([label, value, hint]) => (
              <tr key={label}>
                <th scope="row">{label}</th>
                <td>
                  {value}
                  {hint && <div className={ui.muted}>{hint}</div>}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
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
          <Setup data={data} />
          <Speeds data={data} onRun={info.reload} />
        </>
      ) : (
        <Loading />
      )}
    </ManageFrame>
  )
}
