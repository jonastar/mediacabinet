import { useEffect } from 'react'
import { api } from './api/client'
import { useApi } from './api/useApi'
import { Shell } from './components/Shell'
import { ActivityPage } from './pages/ActivityPage'
import { CalendarPage } from './pages/CalendarPage'
import { EpisodePage } from './pages/EpisodePage'
import { FeedbackPage, FeedbackThreadPage } from './pages/FeedbackPage'
import { HomePage } from './pages/HomePage'
import { LibraryItemPage, LibraryPage } from './pages/LibraryPage'
import { ManagePage } from './pages/manage/ManagePage'
import { SearchPage } from './pages/SearchPage'
import { RequestPage, RequestsPage } from './pages/RequestsPage'
import { NotFoundPage } from './pages/NotFoundPage'
import { PersonPage } from './pages/PersonPage'
import { forgetInvite, returnToInvite } from './lib/invite'
import { holdPairCode, takeHeldPairPath } from './lib/pairCode'
import { match, navigate, usePath } from './lib/router'
import { checkSession, useSession } from './lib/session'
import { AuthPage, PendingPage } from './pages/AuthPage'
import { AccountPage } from './pages/AccountPage'
import { PairPage } from './pages/PairPage'
import { LinkPage } from './pages/LinkPage'
import { PlayerPage } from './pages/PlayerPage'
import { OnboardPage } from './pages/OnboardPage'
import { Failed } from './components/Status'
import { BootScreen } from './components/Brand'
import { useShowCalendar } from './lib/serverInfo'

function Page({ path, admin }: { path: string; admin: boolean }) {
  if (path === '/manage' || path.startsWith('/manage/')) {
    // Only admins can manage; to anyone else these pages don't exist.
    return admin ? <ManagePage path={path} /> : <NotFoundPage />
  }
  if (path === '/account') {
    return <AccountPage />
  }
  if (path === '/pair') {
    return <PairPage />
  }
  if (path === '/') {
    return <HomePage />
  }
  if (path === '/activity') {
    return <ActivityPage />
  }
  if (path === '/calendar') {
    return <CalendarRoute />
  }
  if (path === '/search') {
    return <SearchPage />
  }
  if (path === '/requests') {
    return <RequestsPage />
  }
  const request = match('/requests/:id', path)
  if (request && /^\d+$/.test(request.id)) {
    return <RequestPage key={request.id} id={Number(request.id)} />
  }
  if (path === '/feedback') {
    return <FeedbackPage />
  }
  const feedback = match('/feedback/:id', path)
  if (feedback && /^\d+$/.test(feedback.id)) {
    return <FeedbackThreadPage key={feedback.id} id={Number(feedback.id)} />
  }
  const person = match('/people/:id', path)
  if (person && /^\d+$/.test(person.id)) {
    return <PersonPage key={person.id} id={Number(person.id)} />
  }
  const library = match('/library/:id', path)
  if (library && /^\d+$/.test(library.id)) {
    return <LibraryPage key={library.id} id={Number(library.id)} />
  }
  const libraryItem = match('/library/:library/:id', path)
  if (libraryItem && /^\d+$/.test(libraryItem.library) && /^\d+$/.test(libraryItem.id)) {
    return <LibraryItemPage libraryId={Number(libraryItem.library)} id={Number(libraryItem.id)} />
  }
  const libraryEpisode = match('/library/:library/:series/:id', path)
  if (libraryEpisode && /^\d+$/.test(libraryEpisode.series) && /^\d+$/.test(libraryEpisode.id)) {
    return (
      <EpisodePage
        key={libraryEpisode.id}
        seriesId={Number(libraryEpisode.series)}
        id={Number(libraryEpisode.id)}
      />
    )
  }
  return <NotFoundPage />
}

/** The calendar, unless an admin has hidden it. */
function CalendarRoute() {
  const show = useShowCalendar()
  if (show === null) {
    return null
  }
  return show ? <CalendarPage /> : <NotFoundPage />
}

returnToInvite()
checkSession()

export default function App() {
  const path = usePath()
  const session = useSession()
  const signedIn = session.state === 'signedIn'
  const admin = signedIn && session.user.role === 'admin'
  // Admins go to the first-run setup until it's finished or skipped.
  const server = useApi(admin ? 'onboarding' : null, api.serverSettings)
  // A link to sign up or choose a new password, for whoever opens it.
  const isLink = path === '/invite' || path === '/reset-password'
  const toOnboard =
    server.data?.onboarded === false && path !== '/onboard' && path !== '/pair' && !isLink
  // A pairing link survives a round trip to a sign-in provider, which lands elsewhere.
  useEffect(() => {
    if (signedIn) {
      forgetInvite()
      const held = takeHeldPairPath()
      if (held) {
        navigate(held, { replace: true })
      }
    }
  }, [signedIn])
  useEffect(() => {
    if (toOnboard) {
      navigate('/onboard', { replace: true })
    }
  }, [toOnboard])
  if (session.state === 'checking') {
    return <BootScreen />
  }
  if (session.state === 'unreachable') {
    return <Failed error={session.error} onRetry={checkSession} />
  }
  if (isLink && session.state !== 'setup') {
    return <LinkPage session={session} />
  }
  if (session.state === 'pending') {
    return <PendingPage name={session.user.name} />
  }
  if (session.state !== 'signedIn') {
    holdPairCode()
    return (
      <AuthPage
        setup={session.state === 'setup'}
        options={session.state === 'signedOut' ? session.options : undefined}
      />
    )
  }
  if (admin && ((!server.data && !server.error) || toOnboard)) {
    return <BootScreen />
  }
  if (admin && path === '/onboard') {
    return (
      <OnboardPage
        onDone={async (to) => {
          await server.reload()
          navigate(to, { replace: true })
        }}
      />
    )
  }
  const play = match('/play/:id', path)
  if (play && /^\d+$/.test(play.id)) {
    // Keyed so the next episode starts a fresh player.
    return <PlayerPage key={play.id} id={Number(play.id)} />
  }
  return (
    <Shell>
      <Page path={path} admin={session.user.role === 'admin'} />
    </Shell>
  )
}
