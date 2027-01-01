import type { components } from '../api/schema.d.ts'

type Acquisition = components['schemas']['Acquisition']
type ItemAcquisition = components['schemas']['ItemAcquisition']
type Plugin = components['schemas']['Plugin']

/** The plugin that can try again what this report says failed. */
export function retrier(plugins: Plugin[] | null, report: Acquisition | null): Plugin | null {
  // One that went quiet may still be working on it.
  if (report?.state !== 'failed') {
    return null
  }
  const plugin = plugins?.find((p) => p.source === report.source)
  return plugin?.connected && plugin.about?.capabilities.fetcher?.retry ? plugin : null
}

/** The same for a group: some of it has to have failed, not only gone quiet. */
export function groupRetrier(
  plugins: Plugin[] | null,
  group: { source: string; id: string },
  items: ItemAcquisition[],
): Plugin | null {
  const failed = items.find(
    ({ acquisition: a }) =>
      a.source === group.source && a.group?.id === group.id && a.state === 'failed',
  )
  const plugin = retrier(plugins, failed?.acquisition ?? null)
  return plugin?.about?.capabilities.fetcher?.packs ? plugin : null
}
