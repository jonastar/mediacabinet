import { api, type Library } from '../api/client'
import { useApi } from '../api/useApi'
import { LibraryHeader } from '../components/AddTitle'
import { Poster } from '../components/Poster'
import { Failed, Loading } from '../components/Status'
import { useMode } from '../lib/prefs'
import styles from './Page.module.css'

/** The series in a TV library. */
export function ShowsPage({ library }: { library: Library }) {
  const [mode] = useMode()
  const shows = useApi(`series:${library.id}`, () => api.series(library.id))
  if (shows.error) {
    return <Failed error={shows.error} onRetry={shows.reload} />
  }
  if (!shows.data) {
    return <Loading />
  }
  return (
    <div className={styles.page}>
      <LibraryHeader library={library} onAdded={shows.reload} />
      {shows.data.length === 0 ? (
        <p className={styles.muted}>No shows in this library yet.</p>
      ) : (
        <div className={styles.posterGrid}>
          {shows.data.map((s) => (
            <Poster key={s.id} series={s} mode={mode} />
          ))}
        </div>
      )}
    </div>
  )
}
