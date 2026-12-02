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
  // the regions a place lies within, and everything wider, narrowest first
  const regions = data.regions || {}, RANKS = ['subarea', 'area', 'country', 'major']
  const aboveCache = new Map()
  function above(id) {
    if (aboveCache.has(id)) return aboveCache.get(id)
    const out = [], todo = [...((byId.get(id) || {}).w || [])]
    while (todo.length) { const r = todo.pop(); if (!regions[r] || out.includes(r)) continue; out.push(r); todo.push(...(regions[r].w || [])) }
    out.sort((a, b) => RANKS.indexOf(regions[a].r) - RANKS.indexOf(regions[b].r) || (regions[a].s !== 'formal') - (regions[b].s !== 'formal') || a.localeCompare(b))
    aboveCache.set(id, out); return out
  }
  const rows = [...series.values()]
  for (const r of rows) { const c = data.colls[r.c], pl = byId.get(r.place)
    r.text = [pl.title, pl.id, r.c, c.t, c.k, c.l, c.s, ...above(pl.id).flatMap(g => [regions[g].t, ...(regions[g].a || [])])].join(' ').toLowerCase() }
  const state = { q: '', place: '', region: '' }, listeners = []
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
    const hit = rows.filter(r => (!state.region || above(r.place).includes(state.region)) && (pt ? holds(byId.get(r.place), pt) : words.every(w => r.text.includes(w))))
    const groups = new Map()
    for (const r of hit) { if (!groups.has(r.place)) groups.set(r.place, []); groups.get(r.place).push(r) }
    const order = [...groups.keys()].sort((a, b) => (a === 'world') - (b === 'world') || byId.get(a).title.localeCompare(byId.get(b).title))
    if (state.place && !groups.has(state.place)) state.place = ''
    const filtering = pt || words.length || state.region
    const open = state.place || (order.length === 1 && filtering ? order[0] : '')
    list.textContent = ''
    for (const id of order.slice(0, limit)) {
      const rs = groups.get(id), kinds = [...new Set(rs.map(r => r.c.split('/')[0]))]
      const d = el('details', { name: 'place' }, el('summary', null, el('b', null, byId.get(id).title), el('span', { class: 'dim' }, rs.length + ' · ' + kinds.join(', '))))
      const fill = () => { if (d.querySelector('ul')) return
        const foot = el('li', { class: 'dim' })
        if (id !== 'world') {
          for (const g of above(id)) { const a = el('a', { href: '?region=' + g, title: regions[g].s + ' region' }, regions[g].t); a.onclick = e => { e.preventDefault(); set({ region: g, place: '' }) }; foot.append(a) }
          foot.append(el('a', { href: 'places/' + id + '/catalog.json' }, 'catalogue'))
        }
        d.append(el('ul', { class: 'rows' }, ...rs.map(productLine), foot)) }
      if (id === open) { fill(); d.open = true }
      d.addEventListener('toggle', () => { if (d.open) { fill(); if (state.place !== id) set({ place: id }, true) } else if (state.place === id) set({ place: '' }, true) })
      list.append(d)
    }
    if (order.length > limit) { const b = el('button', { class: 'more', type: 'button' }, 'show ' + Math.min(50, order.length - limit) + ' more of ' + order.length + ' places'); b.onclick = () => { limit += 50; apply() }; list.append(b) }
    status.textContent = pt && !hit.length ? 'No place held here covers ' + pt.lat + ', ' + pt.lon + '.'
      : filtering ? hit.length + ' products in ' + order.length + (order.length === 1 ? ' place' : ' places') + (state.region ? ' within ' + regions[state.region].t : '') + (hit.length ? '' : '. Nothing matches.') : ''
    if (state.region) {
      const c = el('a', { href: 'places/regions/' + state.region + '/catalog.json' }, 'catalogue'), x = el('button', { class: 'more', type: 'button' }, 'all regions'); x.onclick = () => set({ region: '' })
      status.append(' ', c, ' ', x)
    }
    note(pt)
  }
  // the address and the globe follow the state
  function note(pt) {
    const u = new URL(location.href); u.search = ''
    if (state.q) u.searchParams.set('q', state.q)
    if (state.region) u.searchParams.set('region', state.region)
    if (state.place) u.searchParams.set('place', state.place)
    history.replaceState(null, '', u)
    for (const f of listeners) f(state, pt)
  }
  // `quiet`: the list already shows the change (a place was opened or closed by hand), so it is not redrawn
  function set(next, quiet) {
    if (('q' in next && next.q !== state.q) || 'region' in next) limit = 50
    Object.assign(state, next); if (q.value !== state.q) q.value = state.q
    if (quiet) note(point(state.q)); else apply()
  }
  q.addEventListener('input', () => set({ q: q.value }))
  const start = new URLSearchParams(location.search)
  window.esimData = { places, state, set, point, onchange: f => listeners.push(f) }
  // the regions as a closed list at the foot, widest first, each with the number of places beneath it
  const box = document.getElementById('regions'), ids = Object.keys(regions)
  if (ids.length) {
    const count = g => places.filter(p => above(p.id).includes(g)).length
    const walk = (g, depth, seen) => { if (seen.has(g)) return; seen.add(g)
      const a = el('a', { href: '?region=' + g }, regions[g].t); a.onclick = e => { e.preventDefault(); set({ region: g, place: '' }); scrollTo(0, 0) }
      const li = el('li', null, a, el('span', { class: 'dim' }, ' · ' + count(g) + (regions[g].s === 'colloquial' ? ' · colloquial' : ''))); li.style.paddingLeft = depth * 16 + 'px'; box.querySelector('ul').append(li)
      for (const k of ids.filter(k => (regions[k].w || [])[0] === g).sort((a, b) => regions[a].t.localeCompare(regions[b].t))) walk(k, depth + 1, seen) }
    const seen = new Set(); for (const g of ids.filter(g => !(regions[g].w || []).length).sort()) walk(g, 0, seen)
    box.querySelector('summary').textContent = ids.length + ' regions, widest first'; box.hidden = false
  }
  set({ q: start.get('q') || '', region: regions[start.get('region')] ? start.get('region') : '', place: byId.has(start.get('place')) ? start.get('place') : '' })
})()
