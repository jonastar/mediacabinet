import { useLibraryList } from '../api/shared'
import { BackIcon } from './Icons'
import { folderPath } from '../lib/router'
import { Link } from './Link'

/**
 * The back link on a series or movie page: to its library. With `folder`, to
 * that folder of a folder library.
 */
export function LibraryBack({
  libraryId,
  folder,
  className,
}: {
  libraryId: number
  folder?: string
  className?: string
}) {
  const libraries = useLibraryList()
  const library = libraries.data?.find((l) => l.id === libraryId)
  return (
    <Link to={folderPath(libraryId, folder ?? '')} className={className}>
      <BackIcon />
      {folder?.split('/').pop() || library?.name || 'Library'}
    </Link>
  )
}
