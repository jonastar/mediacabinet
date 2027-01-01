import { useEffect } from 'react'
import { match, navigate } from '../../lib/router'
import { ImportPage } from '../libraries/ImportPage'
import { LibraryPage } from '../libraries/LibraryPage'
import { NewLibraryPage } from '../libraries/NewLibrary'
import { OrganizePage } from '../libraries/OrganizePage'
import { isLibraryTab } from '../libraries/tabs'
import { NotFoundPage } from '../NotFoundPage'
import { ReviewPage } from '../ReviewPage'
import { WantedPage } from '../WantedPage'
import { FlaggedPage } from './FlaggedPage'
import { GapsPage } from './GapsPage'
import { GeneralPage } from './GeneralPage'
import { IncomingPage } from './IncomingPage'
import { IntegrationsPage } from './IntegrationsPage'
import { MissingPage } from './MissingPage'
import { Overview } from './Overview'
import { RequestsPage } from './RequestsPage'
import { TaskInspector, TasksPage } from './TasksPage'
import { TranscodingPage } from './TranscodingPage'
import { UsersPage } from './UsersPage'

const isId = (id: string) => /^\d+$/.test(id)

/** Where pages of the old Manage tabs went. */
const MOVED: Record<string, string> = {
  '/manage/libraries': '/manage',
  '/manage/settings': '/manage/integrations',
}

function Redirect({ to }: { to: string }) {
  useEffect(() => navigate(to + window.location.search, { replace: true }), [to])
  return null
}

/** Everything admins look after, under `/manage`; the sidebar leads to each part. */
export function ManagePage({ path: given }: { path: string }) {
  const path = given.replace(/\/+$/, '') || '/manage'
  if (MOVED[path]) {
    return <Redirect to={MOVED[path]} />
  }
  switch (path) {
    case '/manage':
      return <Overview />
    case '/manage/requests':
      return <RequestsPage />
    case '/manage/flagged':
      return <FlaggedPage />
    case '/manage/review':
      return <ReviewPage />
    case '/manage/wanted':
      return <WantedPage />
    case '/manage/incoming':
      return <IncomingPage />
    case '/manage/gaps':
      return <GapsPage />
    case '/manage/missing':
      return <MissingPage />
    case '/manage/general':
      return <GeneralPage />
    case '/manage/tasks':
      return <TasksPage />
    case '/manage/transcoding':
      return <TranscodingPage />
    case '/manage/users':
      return <UsersPage />
    case '/manage/integrations':
      return <IntegrationsPage tab="apps" />
    case '/manage/integrations/keys':
      return <IntegrationsPage tab="keys" />
    case '/manage/integrations/webhooks':
      return <IntegrationsPage tab="webhooks" />
    case '/manage/libraries/new':
      return <NewLibraryPage />
  }
  const task = match('/manage/tasks/:id', path)
  if (task && isId(task.id)) {
    return <TaskInspector key={task.id} id={Number(task.id)} />
  }
  const library = match('/manage/libraries/:id', path)
  if (library && isId(library.id)) {
    return <LibraryPage key={library.id} id={Number(library.id)} tab="folders" />
  }
  const part = match('/manage/libraries/:id/:part', path)
  if (part && isId(part.id)) {
    const id = Number(part.id)
    if (part.part === 'organize') {
      return <OrganizePage key={id} libraryId={id} />
    }
    if (part.part === 'import') {
      return <ImportPage key={id} libraryId={id} />
    }
    if (isLibraryTab(part.part)) {
      return <LibraryPage key={id} id={id} tab={part.part} />
    }
  }
  const root = match('/manage/libraries/:library/roots/:id', path)
  if (root && isId(root.library) && isId(root.id)) {
    return (
      <LibraryPage
        key={root.library}
        id={Number(root.library)}
        tab="folders"
        openRoot={Number(root.id)}
      />
    )
  }
  return <NotFoundPage />
}
