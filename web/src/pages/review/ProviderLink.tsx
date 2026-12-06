import styles from './Review.module.css'

/** The site a provider page is on, as people know it. */
function siteName(url: string): string {
  const host = new URL(url).hostname
  if (host.endsWith('themoviedb.org')) {
    return 'TMDB'
  }
  if (host.endsWith('imdb.com')) {
    return 'IMDb'
  }
  return host
}

export function ProviderLink({ url }: { url?: string | null }) {
  if (!url) {
    return null
  }
  return (
    <a
      className={styles.providerLink}
      href={url}
      target="_blank"
      rel="noreferrer"
      title={`Open on ${siteName(url)}`}
    >
      {siteName(url)} ↗
    </a>
  )
}
