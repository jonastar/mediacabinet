import { api, type AcquisitionGroupCounts, type Plugin } from '../api/client'
import { useApi } from '../api/useApi'

/** Plugins that can search, connected or not. */
export function searchers(plugins: Plugin[] | null): Plugin[] {
  return plugins?.filter((p) => p.about?.capabilities.fetcher?.search) ?? []
}

/** Those that can also look for several episodes at once. */
export function packSearchers(plugins: Plugin[] | null): Plugin[] {
  return searchers(plugins).filter((p) => p.about?.capabilities.fetcher?.packs)
}

/** Whether there's a plugin to search with. Only admins may ask: `on` is false for others. */
export function useCanFind(on = true): boolean {
  const plugins = useApi(on ? 'plugins' : null, api.plugins)
  return on && searchers(plugins.data).length > 0
}

/** Whether there's a plugin that can look for several episodes at once. */
export function useCanFindPacks(on = true): boolean {
  const plugins = useApi(on ? 'plugins' : null, api.plugins)
  return on && packSearchers(plugins.data).length > 0
}

/** Where a group is as a whole. */
export function groupState(g: AcquisitionGroupCounts): 'progress' | 'failed' | 'done' {
  if (g.complete + g.failed < g.total) {
    return 'progress'
  }
  return g.failed > 0 ? 'failed' : 'done'
}

/** `3 of 8 done, 1 failed`. */
export function groupLabel(g: AcquisitionGroupCounts): string {
  const failed = g.failed > 0 ? `, ${g.failed} failed` : ''
  return `${g.complete} of ${g.total} done${failed}`
}
