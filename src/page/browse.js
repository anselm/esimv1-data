// Search and the place filter for the catalogue page. The page is complete without this script; it only hides
// what does not match. State is kept in the address (?q=...&place=...), so a filtered view can be linked.
(function () {
  const places = JSON.parse(document.getElementById('places').textContent)
  const q = document.getElementById('q'), status = document.getElementById('status'), chips = document.querySelector('.chips')
  const items = [...document.querySelectorAll('.item')], articles = [...document.querySelectorAll('article')], sections = [...document.querySelectorAll('main section')]
  const text = new Map()
  for (const a of articles) {
    const head = [...a.children].filter(c => !c.classList.contains('items')).map(c => c.textContent).join(' ').toLowerCase()
    text.set(a, head)
    for (const i of a.querySelectorAll('.item')) text.set(i, (i.textContent + ' ' + (i.dataset.place || '') + ' ' + head).toLowerCase())
  }
  const state = { q: '', place: '' }
  const listeners = []
  // "37.8, -122.4" or "37.8 -122.4": a point, latitude first
  function point(s) {
    const m = s.trim().match(/^(-?\d+(?:\.\d+)?)\s*[, ]\s*(-?\d+(?:\.\d+)?)$/)
    if (!m) return null
    const lat = +m[1], lon = +m[2]
    return Math.abs(lat) <= 90 && Math.abs(lon) <= 180 ? { lat, lon } : null
  }
  const holds = (p, pt) => pt.lon >= p.bbox[0] && pt.lon <= p.bbox[2] && pt.lat >= p.bbox[1] && pt.lat <= p.bbox[3]
  function apply() {
    const pt = point(state.q)
    const at = pt ? new Set(places.filter(p => holds(p, pt)).map(p => p.id)) : null
    const words = pt ? [] : state.q.toLowerCase().split(/\s+/).filter(Boolean)
    const match = el => words.every(w => text.get(el).includes(w))
    let shown = 0
    for (const i of items) {
      const ok = (!state.place || i.dataset.place === state.place) && (at ? at.has(i.dataset.place) : match(i))
      i.hidden = !ok; if (ok) shown++
    }
    const filtering = !!(state.place || at || words.length)
    for (const a of articles) {
      const own = a.querySelectorAll('.item')
      // a collection with no products of its own (a pointer to files kept elsewhere) is matched on its own words
      a.hidden = own.length ? ![...own].some(i => !i.hidden) : (filtering && (!!state.place || !!at || !match(a)))
    }
    for (const s of sections) s.hidden = ![...s.querySelectorAll('article')].some(a => !a.hidden)
    for (const b of chips.children) b.setAttribute('aria-pressed', String(b.dataset.place === state.place))
    const where = pt ? (at.size ? 'hold the point ' + pt.lat + ', ' + pt.lon + ' (' + places.filter(p => at.has(p.id)).map(p => p.title.split(':')[0]).join('; ') + ')' : null) : null
    status.textContent = !filtering ? '' : pt && !at.size ? 'No place held here covers ' + pt.lat + ', ' + pt.lon + '. Tables and outlines of the whole world are not tied to a point.'
      : shown + ' of ' + items.length + ' products' + (where ? ' ' + where : '') + (state.place ? ' for ' + (places.find(p => p.id === state.place) || {}).title : '') + '.'
    if (filtering) { const c = document.createElement('button'); c.textContent = 'show everything'; c.onclick = () => set({ q: '', place: '' }); status.append(c) }
    const u = new URL(location.href); u.search = ''
    if (state.q) u.searchParams.set('q', state.q)
    if (state.place) u.searchParams.set('place', state.place)
    history.replaceState(null, '', u)
    for (const f of listeners) f(state, pt)
  }
  function set(next) { Object.assign(state, next); if (q.value !== state.q) q.value = state.q; apply() }
  q.addEventListener('input', () => set({ q: q.value }))
  for (const p of places) {
    const b = document.createElement('button'); b.type = 'button'; b.dataset.place = p.id; b.textContent = p.title.split(':')[0] + ' ' + p.n
    b.title = p.title + ': ' + p.n + ' products'
    b.onclick = () => set({ place: state.place === p.id ? '' : p.id })
    chips.append(b)
  }
  const start = new URLSearchParams(location.search)
  window.esimData = { places, state, set, point, onchange: f => listeners.push(f) }
  set({ q: start.get('q') || '', place: places.some(p => p.id === start.get('place')) ? start.get('place') : '' })
})()
