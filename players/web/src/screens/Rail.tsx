import { useEffect, useRef, useState } from 'preact/hooks'
import { scrollLeftGoal, slideTo } from '../focus'

/**
 * A row that scrolls sideways. Focus scrolls it with a remote; a pointer has
 * arrows at the ends instead, which aren't buttons so focus never lands on them.
 * Each arrow is the whole end of the rail, so it's easy to hit with LG's pointer.
 */
export function Rail({
  name,
  title,
  className,
  children,
}: {
  name: string
  title?: string
  className?: string
  children: preact.ComponentChildren
}) {
  const itemsRef = useRef<HTMLDivElement>(null)
  const [before, setBefore] = useState(false)
  const [after, setAfter] = useState(false)

  const measure = () => {
    const items = itemsRef.current
    if (items) {
      setBefore(items.scrollLeft > 1)
      setAfter(items.scrollLeft + items.clientWidth < items.scrollWidth - 1)
    }
  }

  useEffect(measure)

  /**
   * Pages by whole cards: forward to the first card that's cut off, back so the
   * first one showing ends up last. Either way a card starts at the rail's edge
   * and not half under an arrow.
   */
  const page = (way: number) => {
    const items = itemsRef.current
    if (!items) {
      return
    }
    const padding = parseFloat(window.getComputedStyle(items).paddingLeft)
    const width = items.clientWidth - 2 * padding
    const at = scrollLeftGoal(items)
    // Where each card is, as the scroll position that would put it first.
    const origin = items.getBoundingClientRect().left - items.scrollLeft + padding
    const cards = Array.prototype.slice.call(items.children).map((card: Element) => {
      const rect = card.getBoundingClientRect()
      return { start: rect.left - origin, end: rect.right - origin }
    }) as Array<{ start: number; end: number }>
    const next =
      way > 0
        ? cards.filter((card) => card.end > at + width + 1)[0]
        : cards.filter((card) => card.start >= at - width - 1)[0]
    let to = next ? next.start : at + way * width
    if (to === at) {
      to = at + way * width
    }
    slideTo(items, to)
  }

  return (
    <section className={className ?? 'rail'} data-rail={name}>
      {title && <h2>{title}</h2>}
      <div className="rail-body">
        <div className="rail-items" ref={itemsRef} data-slides="" onScroll={measure}>
          {children}
        </div>
        {before && (
          <div className="rail-arrow rail-before" onClick={() => page(-1)}>
            <span>‹</span>
          </div>
        )}
        {after && (
          <div className="rail-arrow rail-after" onClick={() => page(1)}>
            <span>›</span>
          </div>
        )}
      </div>
    </section>
  )
}
