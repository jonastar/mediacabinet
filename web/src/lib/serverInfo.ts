import { useServerInfo } from '../api/shared'

/** Whether the server shows the calendar; null until it's known. */
export function useShowCalendar(): boolean | null {
  const server = useServerInfo()
  return server.data ? server.data.show_calendar : null
}
