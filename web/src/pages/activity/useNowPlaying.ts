import { api } from '../../api/client'
import { useApi } from '../../api/useApi'
import { usePoll } from '../../lib/poll'

/** What's playing right now, checked every `everyMs`. */
export function useNowPlaying(everyMs: number) {
  const now = useApi('now-playing', api.nowPlaying)
  usePoll(now.reload, everyMs)
  return now
}
