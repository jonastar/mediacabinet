import { useEffect } from 'react'
import { api } from '../../api/client'
import { useApi } from '../../api/useApi'
import { useLiveEvents } from '../../lib/live'
import { REQUEST_EVENTS } from '../../lib/reports'
import { REVIEW_CHANGED_EVENT, USERS_CHANGED_EVENT } from './events'

/** How much waits for an admin; the sidebar and the overview count the same way. */
export function useCounts() {
  const home = useApi('home', api.home)
  const review = useApi('review', api.review)
  const wanted = useApi('wanted-count', () => api.wanted({ limit: 1 }))
  const users = useApi('users', api.users)
  const reload = () => {
    home.reload()
    review.reload()
    wanted.reload()
  }
  useLiveEvents(
    [
      'file.added',
      'file.missing',
      'file.restored',
      'item.unwanted',
      'item.wanted',
      'link.created',
      'match.needs_review',
      'scan.finished',
      'acquisition.changed',
      'flag.created',
      'flag.resolved',
      'flag.dismissed',
      ...REQUEST_EVENTS,
    ],
    reload,
    1000,
  )
  const reloadReview = review.reload
  const reloadUsers = users.reload
  useEffect(() => {
    window.addEventListener(REVIEW_CHANGED_EVENT, reloadReview)
    window.addEventListener(USERS_CHANGED_EVENT, reloadUsers)
    return () => {
      window.removeEventListener(REVIEW_CHANGED_EVENT, reloadReview)
      window.removeEventListener(USERS_CHANGED_EVENT, reloadUsers)
    }
  }, [reloadReview, reloadUsers])

  const q = review.data
  return {
    attention: home.data?.attention ?? null,
    queue: q,
    review: q ? q.folders.length + q.files.length + q.unmatched.length + q.inbox.length : 0,
    wanted: wanted.data?.total ?? 0,
    waiting: users.data?.filter((u) => u.status === 'pending').length ?? 0,
    error: home.error ?? review.error ?? wanted.error,
    reload,
  }
}
