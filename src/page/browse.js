// The list on the catalogue page: places, one line each, each opening to its products. Search narrows it; only the
// first fifty places are drawn until more are asked for, so the page is the same size whatever the store holds.
// State is kept in the address (?q=...&place=...), so a view can be linked.
(function () {
  const data = JSON.parse(document.getElementById('data').textContent)
  const WORLD = { id: 'world', title: 'The whole world', bbox: null }          // tables and outlines tied to no place
  const places = data.places, byId = new Map([...places, WORLD].map(p => [p.id, p]))
  const q = document.getElementById('q'), status = document.getElementById('status'), list = document.getElementById('list')
  // one line per product series (a collection at a place): the newest date, and how many earlier ones are kept
  const series = new Map()
  for (const p of data.products) {
    const k = p.c + '|' + p.p, s = series.get(k)
    if (!s) series.set(k, { ...p, place: p.p || 'world', earlier: 0 })
    else if (p.d > s.d) series.set(k, { ...p, place: s.place, earlier: s.earlier + 1 })
    else s.earlier++
  }
  const rows = [...series.values()]
  for (const r of rows) { const c = data.colls[r.c], pl = byId.get(r.place); r.text = [pl.title, pl.id, r.c, c.t, c.k, c.l, c.s].join(' ').toLowerCase() }
  const state = { q: '', place: '' }, listeners = []
  let limit = 50
  // "37.8, -122.4" or "37.8 -122.4": a point, latitude first
  function point(s) {
    const m = s.trim().match(/^(-?\d+(?:\.\d+)?)\s*[, ]\s*(-?\d+(?:\.\d+)?)$/)
    if (!m) return null
    const lat = +m[1], lon = +m[2]
    return Math.abs(lat) <= 90 && Math.abs(lon) <= 180 ? { lat, lon } : null
  }
  const holds = (p, pt) => p.bbox && pt.lon >= p.bbox[0] && pt.lon <= p.bbox[2] && pt.lat >= p.bbox[1] && pt.lat <= p.bbox[3]
  const el = (tag, attrs, ...kids) => { const e = document.createElement(tag); for (const k in attrs || {}) e.setAttribute(k, attrs[k]); e.append(...kids); return e }
  const num = n => n.toLocaleString('en-US')
  function productLine(r) {
    const c = data.colls[r.c], li = el('li', null, el('a', { href: r.dir + '/' + r.id + '.json', title: c.t + '. Source: ' + c.s }, el('code', null, r.c)))
    li.append(el('span', { class: 'dim n' }, r.d + (r.earlier ? ' (' + r.earlier + ' earlier)' : '')))
    if (r.n != null) li.append(el('span', { class: 'dim n' }, num(r.n) + ' features'))
    for (const [name, size] of r.f) li.append(c.pub ? el('a', { href: r.dir + '/' + name }, name) : el('span', { class: 'dim' }, name), el('span', { class: 'dim n' }, size))
    if (r.v) li.append(el('a', { href: 'view/massing.html?src=../' + r.dir + '/' + r.v }, '3D'))
    li.append(el('span', { class: 'dim' }, c.pub ? c.l : 'listed only: the source does not allow passing the bytes on'))
    return li
  }
  function apply() {
    const pt = point(state.q)
    const words = pt ? [] : state.q.toLowerCase().split(/\s+/).filter(Boolean)
    const hit = rows.filter(r => pt ? holds(byId.get(r.place), pt) : words.every(w => r.text.includes(w)))
    const groups = new Map()
    for (const r of hit) { if (!groups.has(r.place)) groups.set(r.place, []); groups.get(r.place).push(r) }
    const order = [...groups.keys()].sort((a, b) => (a === 'world') - (b === 'world') || byId.get(a).title.localeCompare(byId.get(b).title))
    if (state.place && !groups.has(state.place)) state.place = ''
    const open = state.place || (order.length === 1 && (pt || words.length) ? order[0] : '')
    list.textContent = ''
    for (const id of order.slice(0, limit)) {
      const rs = groups.get(id), kinds = [...new Set(rs.map(r => r.c.split('/')[0]))]
      const d = el('details', { name: 'place' }, el('summary', null, el('b', null, byId.get(id).title), el('span', { class: 'dim' }, rs.length + ' · ' + kinds.join(', '))))
      const fill = () => { if (d.querySelector('ul')) return
        d.append(el('ul', { class: 'rows' }, ...rs.map(productLine), ...(id === 'world' ? [] : [el('li', null, el('a', { class: 'dim', href: 'places/' + id + '/catalog.json' }, 'this place as a catalogue'))]))) }
      if (id === open) { fill(); d.open = true }
      d.addEventListener('toggle', () => { if (d.open) { fill(); if (state.place !== id) set({ place: id }, true) } else if (state.place === id) set({ place: '' }, true) })
      list.append(d)
    }
    if (order.length > limit) { const b = el('button', { class: 'more', type: 'button' }, 'show ' + Math.min(50, order.length - limit) + ' more of ' + order.length + ' places'); b.onclick = () => { limit += 50; apply() }; list.append(b) }
    status.textContent = pt && !hit.length ? 'No place held here covers ' + pt.lat + ', ' + pt.lon + '.'
      : pt || words.length ? hit.length + ' products in ' + order.length + (order.length === 1 ? ' place' : ' places') + (hit.length ? '' : '. Nothing matches.') : ''
    note(pt)
  }
  // the address and the globe follow the state
  function note(pt) {
    const u = new URL(location.href); u.search = ''
    if (state.q) u.searchParams.set('q', state.q)
    if (state.place) u.searchParams.set('place', state.place)
    history.replaceState(null, '', u)
    for (const f of listeners) f(state, pt)
  }
  // `quiet`: the list already shows the change (a place was opened or closed by hand), so it is not redrawn
  function set(next, quiet) {
    if ('q' in next && next.q !== state.q) limit = 50
    Object.assign(state, next); if (q.value !== state.q) q.value = state.q
    if (quiet) note(point(state.q)); else apply()
  }
  q.addEventListener('input', () => set({ q: q.value }))
  const start = new URLSearchParams(location.search)
  window.esimData = { places, state, set, point, onchange: f => listeners.push(f) }
  set({ q: start.get('q') || '', place: byId.has(start.get('place')) ? start.get('place') : '' })
})()
