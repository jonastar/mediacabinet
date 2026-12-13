// Artwork for the demo shows in store screenshots: drawn landscapes, so the
// screenshots show no one's real posters. Used by store-assets.mjs.

/** How each demo show looks, and what it's about. Titles are seed-demo's. */
export const SHOWS = {
  'Kitsune Road': {
    genres: ['Animation', 'Fantasy', 'Adventure'],
    sky: ['#2a1838', '#b4463a', '#f0a05a'],
    sun: { x: 0.68, y: 0.5, r: 0.09, color: '#ffe3ad' },
    land: ['#6b2c3c', '#45203a', '#26132a'],
    shape: 'mountains',
  },
  'Harbor Lights': {
    overview:
      'A coastal town keeps its secrets until a new harbour master starts asking about a boat that went out in a storm and never came back.',
    genres: ['Drama', 'Mystery'],
    sky: ['#0b1230', '#1d2f5c', '#3c4f7d'],
    sun: { x: 0.22, y: 0.24, r: 0.05, color: '#e9ecf5' },
    land: ['#18223f', '#0e1530'],
    shape: 'hills',
    water: '#0a1128',
    lights: '#ffcf7a',
    stars: 40,
  },
  Lowland: {
    overview:
      'Three families farm the same flood plain in a wet year. When the dikes start to give, old arguments over land come back.',
    genres: ['Drama'],
    sky: ['#9aa69a', '#c8cdbd', '#e6e2cf'],
    sun: { x: 0.3, y: 0.5, r: 0.05, color: '#f7f4e6' },
    land: ['#7d8c6a', '#5e6e50', '#3e4c36'],
    shape: 'fields',
    fog: true,
  },
  'The Long Orbit': {
    overview:
      'Six people on a research ship, nine years from home, and a signal from somewhere it shouldn’t be.',
    genres: ['Sci-Fi', 'Drama'],
    sky: ['#05060d', '#0b1024', '#16203f'],
    planet: { color: '#2bb5a6', shade: '#0f3f4a' },
    stars: 140,
  },
  'Paper Saints': {
    overview: 'A forger of church records is hired to find a girl who, on paper, never existed.',
    genres: ['Crime', 'Drama'],
    sky: ['#efe4d0', '#e6d4b6', '#d9c09a'],
    sun: { x: 0.3, y: 0.36, r: 0.13, color: '#b8372e' },
    land: ['#c9a77c', '#9c6b4a', '#5c3a2c'],
    shape: 'hills',
    paper: true,
  },
  'Signal & Noise': {
    overview:
      'A late-night radio host takes a call from a listener who describes a crime that hasn’t happened yet.',
    genres: ['Thriller', 'Mystery'],
    sky: ['#071a1c', '#0c2a2c', '#123a3a'],
    waves: '#2bb5a6',
  },
  'The Quiet Year': {
    overview:
      'After a loss, a father and his teenage son spend a winter in a cabin with no phone signal and a lot left unsaid.',
    genres: ['Drama', 'Family'],
    sky: ['#c9d6e2', '#dfe7ee', '#f2f4f5'],
    sun: { x: 0.74, y: 0.3, r: 0.06, color: '#ffffff' },
    land: ['#b8c7d4', '#94a8ba', '#6d8296'],
    shape: 'hills',
    snow: true,
  },
  Ferrymen: {
    overview:
      'The crew of a river ferry, the regulars who ride it every day, and the town on either bank.',
    genres: ['Comedy'],
    sky: ['#f6c27a', '#ef8f5f', '#8d4a64'],
    sun: { x: 0.5, y: 0.56, r: 0.12, color: '#fff0c2' },
    land: ['#5b3352'],
    shape: 'fields',
    water: '#3d2a4a',
    boat: true,
  },
}

/** What Kitsune Road's episodes are about, in seed-demo's order. */
export const KITSUNE_EPISODES = [
  'Kiri meets a traveller who has been waiting at the same crossroads for forty years.',
  'A lantern maker asks Kiri to carry a lantern to a house that burned down long ago.',
  'Market day in the valley town, and a fox who can’t resist a bargain.',
  'An old debt comes due, and it isn’t Kiri’s, but it’s hers to pay.',
  'Snow closes the pass, and the inn fills with people who have reasons to be alone.',
  'A detour to the hot springs goes wrong when the bathhouse keeper recognises Kiri.',
  'Kiri finds out what her second tail is for.',
  'The road ends at the first shrine, and the first season with it.',
  'Kiri comes back to the shrine and finds someone has taken her place.',
  'A box of paper charms, each with a name, and one of them is hers.',
]

/** A repeatable random number from 0 to 1, from a string. */
function random(seed) {
  let h = 1779033703 ^ seed.length
  for (let i = 0; i < seed.length; i++) {
    h = Math.imul(h ^ seed.charCodeAt(i), 3432918353)
    h = (h << 13) | (h >>> 19)
  }
  return () => {
    h = Math.imul(h ^ (h >>> 16), 2246822507)
    h = Math.imul(h ^ (h >>> 13), 3266489909)
    h ^= h >>> 16
    return (h >>> 0) / 4294967296
  }
}

/** A ridge line across the picture, closed along the bottom. */
function ridge(rand, w, h, base, height, shape) {
  const steps = shape === 'mountains' ? 9 : shape === 'fields' ? 3 : 5
  const points = []
  for (let i = 0; i <= steps; i++) {
    const x = (i / steps) * w
    const jitter = shape === 'mountains' ? (i % 2 ? -1 : 0.4) : rand() * 2 - 1
    points.push([x, base - height * (0.5 + jitter * 0.5 * rand())])
  }
  let d = `M0 ${h} L${points[0][0]} ${points[0][1]}`
  for (let i = 1; i < points.length; i++) {
    const [x, y] = points[i]
    if (shape === 'mountains') {
      d += ` L${x.toFixed(1)} ${y.toFixed(1)}`
    } else {
      const [px, py] = points[i - 1]
      const mx = (px + x) / 2
      d += ` C${mx.toFixed(1)} ${py.toFixed(1)} ${mx.toFixed(1)} ${y.toFixed(1)} ${x.toFixed(1)} ${y.toFixed(1)}`
    }
  }
  return `${d} L${w} ${h} Z`
}

/** The landscape as SVG, `w` by `h`. `seed` varies it, for episodes. */
function scene(show, w, h, seed) {
  const rand = random(seed)
  const parts = []
  const defs = []
  const [top, middle, bottom] = show.sky
  defs.push(`<linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="${top}"/><stop offset="0.6" stop-color="${middle}"/>
    <stop offset="1" stop-color="${bottom}"/></linearGradient>`)
  parts.push(`<rect width="${w}" height="${h}" fill="url(#sky)"/>`)

  const unit = Math.min(w, h)
  for (let i = 0; i < (show.stars ?? 0); i++) {
    const r = rand() * unit * 0.0025 + 0.4
    const opacity = (0.3 + rand() * 0.7).toFixed(2)
    parts.push(
      `<circle cx="${(rand() * w).toFixed(1)}" cy="${(rand() * h * 0.7).toFixed(1)}" r="${r.toFixed(2)}" fill="#fff" opacity="${opacity}"/>`,
    )
  }
  if (show.sun) {
    const { x, y, r, color } = show.sun
    const sx = (x + (rand() - 0.5) * 0.3) * w
    const sy = y * h
    defs.push(`<radialGradient id="glow"><stop offset="0" stop-color="${color}" stop-opacity="0.55"/>
      <stop offset="1" stop-color="${color}" stop-opacity="0"/></radialGradient>`)
    parts.push(`<circle cx="${sx}" cy="${sy}" r="${r * unit * 4}" fill="url(#glow)"/>`)
    parts.push(`<circle cx="${sx}" cy="${sy}" r="${r * unit}" fill="${color}"/>`)
  }
  if (show.planet) {
    const cx = w * (0.62 + rand() * 0.2)
    const cy = h * 1.25
    const r = Math.max(w, h) * 0.75
    defs.push(`<radialGradient id="planet" cx="0.35" cy="0.2" r="0.9">
      <stop offset="0" stop-color="${show.planet.color}"/><stop offset="0.7" stop-color="${show.planet.shade}"/>
      <stop offset="1" stop-color="#03060a"/></radialGradient>`)
    parts.push(
      `<circle cx="${cx}" cy="${cy}" r="${r * 1.02}" fill="${show.planet.color}" opacity="0.18"/>`,
    )
    parts.push(`<circle cx="${cx}" cy="${cy}" r="${r}" fill="url(#planet)"/>`)
  }
  if (show.waves) {
    for (let i = 0; i < 14; i++) {
      const y0 = h * (0.25 + i * 0.045)
      const amp = h * (0.02 + rand() * 0.06) * (i % 3 === 0 ? 2 : 1)
      const freq = 2 + rand() * 3
      const phase = rand() * Math.PI * 2
      let d = ''
      for (let x = 0; x <= w; x += w / 120) {
        const y =
          y0 + Math.sin((x / w) * Math.PI * 2 * freq + phase) * amp * Math.sin((x / w) * Math.PI)
        d += `${d ? 'L' : 'M'}${x.toFixed(1)} ${y.toFixed(1)}`
      }
      const opacity = (0.15 + (i === 6 ? 0.8 : rand() * 0.35)).toFixed(2)
      parts.push(
        `<path d="${d}" fill="none" stroke="${show.waves}" stroke-width="${(unit * 0.004).toFixed(1)}" opacity="${opacity}"/>`,
      )
    }
  }

  const horizon = show.water ? 0.62 : 0.72
  const land = show.land ?? []
  land.forEach((color, i) => {
    const base = h * (horizon + i * 0.08)
    const height = h * (show.shape === 'mountains' ? 0.32 - i * 0.07 : 0.12 - i * 0.02)
    const d = ridge(rand, w, h, base, height, show.shape)
    const shadow = show.paper ? ' filter="url(#paper)"' : ''
    parts.push(`<path d="${d}" fill="${color}"${shadow}/>`)
    if (show.lights && i === land.length - 1) {
      for (let n = 0; n < 26; n++) {
        const x = rand() * w
        const y = base - height * 0.2 + rand() * h * 0.06
        parts.push(
          `<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${(unit * 0.004).toFixed(1)}" fill="${show.lights}"/>`,
        )
      }
    }
  })
  if (show.paper) {
    defs.push(`<filter id="paper" x="-5%" y="-5%" width="110%" height="120%">
      <feDropShadow dx="0" dy="${unit * -0.008}" stdDeviation="${unit * 0.008}" flood-opacity="0.35"/></filter>`)
  }
  if (show.water) {
    const y = h * (horizon + land.length * 0.08 - 0.02)
    parts.push(`<rect y="${y}" width="${w}" height="${h - y}" fill="${show.water}"/>`)
    const color = show.lights ?? show.sun?.color ?? '#fff'
    for (let i = 0; i < 18; i++) {
      const ly = y + (h - y) * rand()
      const lw = w * (0.04 + rand() * 0.18)
      const lx = show.sun ? show.sun.x * w - lw / 2 + (rand() - 0.5) * w * 0.25 : rand() * w
      parts.push(
        `<rect x="${lx.toFixed(1)}" y="${ly.toFixed(1)}" width="${lw.toFixed(1)}" height="${(unit * 0.004).toFixed(1)}" fill="${color}" opacity="${(0.2 + rand() * 0.5).toFixed(2)}"/>`,
      )
    }
    if (show.boat) {
      const bx = w * (0.2 + rand() * 0.5)
      const by = y + (h - y) * 0.3
      const s = unit * 0.12
      parts.push(`<path d="M${bx} ${by} l${s * 2.2} 0 l${-s * 0.3} ${s * 0.35} l${-s * 1.6} 0 Z
        M${bx + s * 0.5} ${by} l0 ${-s * 0.45} l${s * 0.9} 0 l0 ${s * 0.45} Z" fill="#2a1830"/>`)
    }
  }
  if (show.snow) {
    for (let i = 0; i < 90; i++) {
      parts.push(
        `<circle cx="${(rand() * w).toFixed(1)}" cy="${(rand() * h).toFixed(1)}" r="${(unit * (0.002 + rand() * 0.004)).toFixed(1)}" fill="#fff" opacity="0.8"/>`,
      )
    }
  }
  if (show.fog) {
    defs.push(`<linearGradient id="fog" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0.45" stop-color="#e6e2cf" stop-opacity="0"/><stop offset="0.8" stop-color="#e6e2cf" stop-opacity="0.55"/>
      <stop offset="1" stop-color="#e6e2cf" stop-opacity="0"/></linearGradient>`)
    parts.push(`<rect width="${w}" height="${h}" fill="url(#fog)"/>`)
  }

  // Grain and a darker edge, so flat colours read as a picture.
  defs.push(`<filter id="grain"><feTurbulence type="fractalNoise" baseFrequency="0.9" numOctaves="2" seed="${Math.floor(rand() * 100)}"/>
    <feColorMatrix values="0 0 0 0 0.5  0 0 0 0 0.5  0 0 0 0 0.5  0 0 0 0.35 0"/></filter>`)
  defs.push(`<radialGradient id="edge" r="0.75"><stop offset="0.6" stop-color="#000" stop-opacity="0"/>
    <stop offset="1" stop-color="#000" stop-opacity="0.35"/></radialGradient>`)
  parts.push(`<rect width="${w}" height="${h}" filter="url(#grain)" opacity="0.5"/>`)
  parts.push(`<rect width="${w}" height="${h}" fill="url(#edge)"/>`)

  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">
    <defs>${defs.join('')}</defs>${parts.join('')}</svg>`
}

/** Sizes to draw at; a little bigger than the server asks TMDB for, for a 1080p screen. */
export const SIZES = {
  poster: [500, 750],
  backdrop: [1920, 1080],
  still: [780, 439],
}

/** A page with a show's picture. `variant` tells episodes' pictures apart. */
export function artPage(title, kind, variant) {
  const [w, h] = SIZES[kind]
  const svg = scene(SHOWS[title], w, h, `${title}/${kind}/${variant}`)
  return `<!DOCTYPE html><html><head><style>
    html, body { margin: 0; width: ${w}px; height: ${h}px; overflow: hidden; }
    svg { display: block; }
  </style></head><body>${svg}</body></html>`
}
