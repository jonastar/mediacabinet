import { useEffect, useRef } from 'preact/hooks'
import { platform, type RemoteAction } from './platform'

/**
 * Focus, by the rules in `docs/design-language.md`. Arrow keys move to the nearest
 * control in that direction, and coming back to a rail returns to the last item
 * used in it. A pointer moves the same focus by hovering.
 *
 * Controls are marked up for this:
 * - `data-first`: where focus starts on a screen
 * - `data-key`: names a control, so focus can find it again after a re-render
 * - `data-rail`, on a container: its controls form a rail
 * - `data-default`: where focus lands in a rail with nothing to return to
 * - `data-aside`, on a container: beside every screen, like the sidebar, so it
 *   isn't where a screen's focus starts while there's anything else
 * - `data-slides`, on a rail's row: it scrolls sideways to what's focused in it,
 *   and nothing else does
 */

const SELECTOR = 'button:not([disabled]), input'
const ARROWS: Record<number, 'left' | 'up' | 'right' | 'down'> = {
  37: 'left',
  38: 'up',
  39: 'right',
  40: 'down',
}

function controls(): HTMLElement[] {
  return Array.prototype.slice.call(document.querySelectorAll(SELECTOR))
}

/** How far `to` is from `from` going this way, or null if it isn't that way. */
function distance(from: ClientRect, to: ClientRect, way: string): number | null {
  const fromX = from.left + from.width / 2
  const fromY = from.top + from.height / 2
  const toX = to.left + to.width / 2
  const toY = to.top + to.height / 2
  // Straight ahead counts for more than off to the side, so rails stay rails.
  switch (way) {
    case 'left':
      return to.right <= from.left + 1 ? fromX - toX + Math.abs(fromY - toY) * 3 : null
    case 'right':
      return to.left >= from.right - 1 ? toX - fromX + Math.abs(fromY - toY) * 3 : null
    case 'up':
      return to.bottom <= from.top + 1 ? fromY - toY + Math.abs(fromX - toX) : null
    default:
      return to.top >= from.bottom - 1 ? toY - fromY + Math.abs(fromX - toX) : null
  }
}

/** How long a rail takes to slide sideways. */
const SLIDE_MS = 250

type Slide = { from: number; to: number; start: number }

/** Rails sliding sideways, until they get there. */
const slides = new WeakMap<HTMLElement, Slide>()

const reducedMotion = () =>
  window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches

/** Where `el` is scrolled sideways to, or will be once it stops sliding. */
export function scrollLeftGoal(el: HTMLElement): number {
  const slide = slides.get(el)
  return slide ? slide.to : el.scrollLeft
}

/**
 * Scrolls `el` sideways to `to`, slowing as it gets there, or at once if not
 * `smooth`. By hand, as `scroll-behavior` needs Chromium 61. A new goal on the
 * way starts from wherever it has got to.
 */
export function slideTo(el: HTMLElement, to: number, smooth = true) {
  const goal = Math.max(0, Math.min(to, el.scrollWidth - el.clientWidth))
  if (!smooth || reducedMotion()) {
    slides.delete(el)
    el.scrollLeft = goal
    return
  }
  const moving = slides.has(el)
  slides.set(el, { from: el.scrollLeft, to: goal, start: performance.now() })
  if (moving) {
    return
  }
  const step = () => {
    const slide = slides.get(el)
    if (!slide) {
      return
    }
    const done = Math.min(1, (performance.now() - slide.start) / SLIDE_MS)
    const eased = 1 - Math.pow(1 - done, 3)
    el.scrollLeft = Math.round(slide.from + (slide.to - slide.from) * eased)
    if (done < 1) {
      requestAnimationFrame(step)
    } else {
      slides.delete(el)
    }
  }
  requestAnimationFrame(step)
}

/** Scrolls whatever holds `el` until it's on screen, with room around it. */
function reveal(el: HTMLElement, smooth: boolean) {
  const ROOM = 96
  let parent = el.parentElement
  while (parent) {
    const style = window.getComputedStyle(parent)
    const rect = el.getBoundingClientRect()
    const box = parent.getBoundingClientRect()
    if (!parent.hasAttribute('data-slides')) {
      // Only rails go sideways. A browser focusing something cut off at a
      // screen's edge scrolls the whole screen over, so that goes back.
      if (parent.scrollLeft) {
        parent.scrollLeft = 0
      }
    } else if (parent.scrollWidth > parent.clientWidth) {
      // Measured from where a slide on its way will leave it, so holding a key
      // carries on rather than pulling back.
      const goal = scrollLeftGoal(parent)
      const left = rect.left - (goal - parent.scrollLeft)
      const right = rect.right - (goal - parent.scrollLeft)
      if (right + ROOM > box.right) {
        slideTo(parent, goal + right + ROOM - box.right, smooth)
      } else if (left - ROOM < box.left) {
        slideTo(parent, goal - (box.left - left + ROOM), smooth)
      }
    }
    if (style.overflowY === 'hidden' && parent.scrollHeight > parent.clientHeight) {
      if (rect.bottom + ROOM > box.bottom) {
        parent.scrollTop += rect.bottom + ROOM - box.bottom
      } else if (rect.top - ROOM < box.top) {
        parent.scrollTop -= box.top - rect.top + ROOM
      }
    }
    parent = parent.parentElement
  }
}

/** Focuses `el`, sliding rails to it, or jumping when a screen opens. */
function focus(el: HTMLElement, smooth = true) {
  // A browser scrolls a rail to whatever is focused in it, at once, so a second
  // key pressed while the rail slides would jump it on and slide it back. The
  // rail stays where it is, and slides from there.
  const rails: Array<{ el: HTMLElement; left: number }> = []
  for (let at = el.parentElement; at; at = at.parentElement) {
    if (at.hasAttribute('data-slides')) {
      rails.push({ el: at, left: at.scrollLeft })
    }
  }
  el.focus()
  for (const rail of rails) {
    rail.el.scrollLeft = rail.left
  }
  reveal(el, smooth)
}

/** Moves focus to `el` for a screen that places it itself, as when a list opens. */
export function focusOn(el: Element | null | undefined) {
  if (el) {
    focus(el as HTMLElement)
  }
}

/** The nearest container of `el`, itself included, with this attribute. */
function holder(el: Element | null, attribute: string): Element | null {
  let at = el
  while (at && !at.hasAttribute(attribute)) {
    at = at.parentElement
  }
  return at
}

const railOf = (el: Element) => holder(el, 'data-rail')

/** The usable button that `el` is in, if any. */
function buttonAt(el: Element | null): HTMLButtonElement | null {
  let at = el
  while (at && at.tagName !== 'BUTTON') {
    at = at.parentElement
  }
  return at && !(at as HTMLButtonElement).disabled ? (at as HTMLButtonElement) : null
}

/** The key of the last item focused in each rail, for as long as the app is open. */
const lastInRail: Record<string, string> = {}

/** Where focus should land when moving to `best`, which may be in another rail. */
function landing(current: HTMLElement, best: HTMLElement): HTMLElement {
  const rail = railOf(best)
  if (!rail || rail === railOf(current)) {
    return best
  }
  const last = lastInRail[rail.getAttribute('data-rail') as string]
  const inRail = controls().filter((el) => railOf(el) === rail)
  return (
    inRail.filter((el) => el.getAttribute('data-key') === last)[0] ??
    inRail.filter((el) => el.hasAttribute('data-default'))[0] ??
    best
  )
}

function move(way: string) {
  const all = controls()
  const current = document.activeElement as HTMLElement | null
  if (!current || all.indexOf(current) < 0) {
    if (all[0]) {
      focus(all[0])
    }
    return
  }
  const from = current.getBoundingClientRect()
  // Something beside the screen is entered only by going left, and up and down
  // stay in it, so moving about a screen never lands there by being nearest.
  const inAside = !!holder(current, 'data-aside')
  const reachable = (el: HTMLElement) =>
    way === 'left' || way === 'right' || !!holder(el, 'data-aside') === inAside
  // Sideways, the rest of a rail comes first. Its cards may still be sliding in,
  // so a key held down can get ahead of them, and then the sidebar can be nearer
  // than the next card. Another rail is never sideways: at a rail's end, a key
  // held down stops there rather than dropping into the row below.
  const rail = way === 'left' || way === 'right' ? railOf(current) : null
  const otherRail = (el: HTMLElement) => {
    const its = railOf(el)
    return !!rail && !!its && its !== rail && !holder(el, 'data-aside')
  }
  let best: HTMLElement | null = null
  let bestDistance = Infinity
  let bestInRail = false
  for (const el of all) {
    if (
      el !== current &&
      reachable(el) &&
      !otherRail(el) &&
      (way !== 'right' || !holder(el, 'data-aside'))
    ) {
      const d = distance(from, el.getBoundingClientRect(), way)
      const inRail = !!rail && railOf(el) === rail
      if (d !== null && ((inRail && !bestInRail) || (inRail === bestInRail && d < bestDistance))) {
        best = el
        bestDistance = d
        bestInRail = inRail
      }
    }
  }
  if (best) {
    focus(landing(current, best))
  }
}

/** Set by screens that use the arrow keys themselves, such as the player. */
let handlingArrows = false

/** A pointer is in use, so what only a pointer needs is showing. */
function setPointer(active: boolean) {
  document.documentElement.className = active ? 'pointer' : ''
}

/** Whether focus just moved, or would next move, because of the pointer and not a key. */
export const usingPointer = () => document.documentElement.className === 'pointer'

const pointerListeners: Array<() => void> = []

/** Hears the pointer moving, for screens that show things when it does. */
export function usePointerMove(onMove: () => void) {
  useEffect(() => {
    pointerListeners.push(onMove)
    return () => {
      pointerListeners.splice(pointerListeners.indexOf(onMove), 1)
    }
  }, [onMove])
}

/**
 * LG's Magic Remote, and any mouse: hovering moves focus, so there's only ever
 * one highlighted control, and the wheel scrolls, since nothing here has
 * scrollbars. Pressing an arrow key hides LG's cursor and carries on from there.
 */
function startPointer() {
  let lastX = -1
  let lastY = -1
  document.addEventListener('mousemove', (event) => {
    // Browsers also send this when the page moves under a still pointer, which
    // mustn't take focus from wherever the remote has just moved it.
    if (event.screenX === lastX && event.screenY === lastY) {
      return
    }
    lastX = event.screenX
    lastY = event.screenY
    setPointer(true)
    // Not text fields: focusing one can open the on-screen keyboard.
    const button = buttonAt(event.target as Element)
    if (button && button !== document.activeElement) {
      button.focus({ preventScroll: true })
    }
    for (const listener of pointerListeners.slice()) {
      listener()
    }
  })
  // A click on nothing would drop focus, and something is always focused.
  document.addEventListener('mousedown', (event) => {
    const target = event.target as Element
    if (!buttonAt(target) && target.tagName !== 'INPUT') {
      event.preventDefault()
    }
  })
  document.addEventListener('wheel', (event) => {
    let at = event.target as HTMLElement | null
    while (at) {
      const scrolls =
        window.getComputedStyle(at).overflowY === 'hidden' && at.scrollHeight > at.clientHeight
      if (scrolls) {
        at.scrollTop += event.deltaY
        return
      }
      at = at.parentElement
    }
  })
  // webOS says when its cursor goes away, which it does by itself after a while.
  document.addEventListener('cursorStateChange', (event) => {
    if (!(event as CustomEvent<{ visibility: boolean }>).detail.visibility) {
      setPointer(false)
    }
  })
}

/** Handles arrow keys and the pointer for the whole app. */
export function startFocus() {
  startPointer()
  document.addEventListener('focusin', (event) => {
    const el = event.target as Element
    const rail = railOf(el)
    const key = el.getAttribute('data-key')
    if (rail && key) {
      lastInRail[rail.getAttribute('data-rail') as string] = key
    }
  })
  document.addEventListener('keydown', (event) => {
    setPointer(false)
    const way = ARROWS[event.keyCode]
    if (!way || handlingArrows) {
      return
    }
    const target = event.target as HTMLElement
    // Left and right move the caret inside a text field that has text.
    if (
      target.tagName === 'INPUT' &&
      (target as HTMLInputElement).value &&
      (way === 'left' || way === 'right')
    ) {
      return
    }
    event.preventDefault()
    move(way)
  })
}

/** Where focus was on a screen, to go back to. */
export interface Place {
  key: string | null
  rail: string | null
}

export function currentPlace(): Place | null {
  const el = document.activeElement
  if (!el || el === document.body) {
    return null
  }
  return { key: el.getAttribute('data-key'), rail: railOf(el)?.getAttribute('data-rail') ?? null }
}

let returningTo: Place | null = null

/** The next screen to take focus goes back to this place, as far as it still exists. */
export function returnTo(place: Place | null | undefined) {
  returningTo = place ?? null
}

/** The control focus is going back to, for a screen that must first render it. */
export function returningKey() {
  return returningTo?.key ?? null
}

/** The control that was at `place`, or the first one in its rail if that one's gone. */
function find(all: HTMLElement[], place: Place | null) {
  if (!place) {
    return null
  }
  return (
    all.filter((el) => place.key !== null && el.getAttribute('data-key') === place.key)[0] ??
    all.filter((el) => railOf(el)?.getAttribute('data-rail') === place.rail)[0] ??
    null
  )
}

/**
 * Something is always focused: where the person was when coming back to a screen,
 * or else the control marked `data-first`, or else the first. Until `ready`
 * (truthy), a screen still loading waits rather than settle for something beside
 * it or showing early, such as its crumbs.
 */
export function useInitialFocus(ready: unknown) {
  /** Done for this screen: later calls leave focus be while it's still on something. */
  const doneRef = useRef(false)
  useEffect(() => {
    const active = document.activeElement
    if (doneRef.current && active && active !== document.body && document.body.contains(active)) {
      return
    }
    const everything = controls()
    const own = everything.filter((el) => !holder(el, 'data-aside'))
    // The place being returned to may be beside the screen, as after the sidebar's Settings.
    const back = find(everything, returningTo)
    if (!back && !ready) {
      return
    }
    const all = own.length > 0 ? own : everything
    const first = back ?? all.filter((el) => el.hasAttribute('data-first'))[0] ?? all[0]
    if (!first) {
      return
    }
    returningTo = null
    doneRef.current = true
    focus(first, false)
  }, [ready])
}

/** Hears every key, and takes the arrow keys from focus movement while `takesArrows`. */
export function useKeys(
  onKey: (keyCode: number, event: KeyboardEvent) => boolean | void,
  takesArrows = true,
) {
  useEffect(() => {
    handlingArrows = takesArrows
    const listener = (event: KeyboardEvent) => {
      if (onKey(event.keyCode, event)) {
        event.preventDefault()
      }
    }
    document.addEventListener('keydown', listener)
    return () => {
      handlingArrows = false
      document.removeEventListener('keydown', listener)
    }
  }, [onKey, takesArrows])
}

let backHandler: (() => boolean) | null = null

/** Gives this screen first say on Back, to close its own layers; true if it did something. */
export function useBack(handler: () => boolean) {
  useEffect(() => {
    backHandler = handler
    return () => {
      backHandler = null
    }
  }, [handler])
}

/** Whether the screen showing dealt with Back itself. */
export function screenHandledBack() {
  return backHandler ? backHandler() : false
}

/** Calls `handler` for remote buttons with a meaning, such as Back. */
export function useRemote(handler: (action: RemoteAction) => void) {
  useEffect(() => {
    const listener = (event: KeyboardEvent) => {
      const action = platform.keys[event.keyCode]
      if (!action) {
        return
      }
      // Backspace edits a text field; it's only Back elsewhere.
      if (event.keyCode === 8 && (event.target as HTMLElement).tagName === 'INPUT') {
        return
      }
      event.preventDefault()
      handler(action)
    }
    document.addEventListener('keydown', listener)
    return () => document.removeEventListener('keydown', listener)
  }, [handler])
}
