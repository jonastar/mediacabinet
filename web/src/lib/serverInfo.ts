import { api } from '../api/client'
import { useApi } from '../api/useApi'
import { useLiveEvents } from './live'

/** Whether the server shows the calendar; null until it's known. */
export function useShowCalendar(): boolean | null {
  const server = useApi('server-info', api.serverInfo)
  useLiveEvents(['server.changed'], server.reload)
  return server.data ? server.data.show_calendar : null
}
