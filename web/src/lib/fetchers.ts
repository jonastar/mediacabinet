import { api, type Plugin } from '../api/client'
import { useApi } from '../api/useApi'

/** Plugins that can search, connected or not. */
export function searchers(plugins: Plugin[] | null): Plugin[] {
  return plugins?.filter((p) => p.about?.capabilities.fetcher?.search) ?? []
}

/** Whether there's a plugin to search with. Only admins may ask: `on` is false for others. */
export function useCanFind(on = true): boolean {
  const plugins = useApi(on ? 'plugins' : null, api.plugins)
  return on && searchers(plugins.data).length > 0
}
