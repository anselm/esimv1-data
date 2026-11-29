// A small globe of the places held. Drag to turn, scroll or pinch to come closer. A click on a place filters the
// list to it; a click anywhere else asks which products hold that point. Country outlines are the store's own
// Natural Earth product. If three.js or WebGL is not to be had, the globe is removed and the page works without it.
const box = document.getElementById('globe')
try {
  const THREE = await import('three')
  const { OrbitControls } = await import('three/addons/controls/OrbitControls.js')
  const api = window.esimData, places = api.places
  const css = n => getComputedStyle(document.documentElement).getPropertyValue(n).trim()
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true })
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2)); box.prepend(renderer.domElement)
  const scene = new THREE.Scene(), camera = new THREE.PerspectiveCamera(32, 1, 0.01, 20)
  const xyz = (lon, lat, r = 1) => { const a = lat * Math.PI / 180, b = lon * Math.PI / 180; return new THREE.Vector3(r * Math.cos(a) * Math.sin(b), r * Math.sin(a), r * Math.cos(a) * Math.cos(b)) }
  const ball = new THREE.Mesh(new THREE.SphereGeometry(1, 64, 32), new THREE.MeshBasicMaterial()); scene.add(ball)
  const land = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicMaterial()); scene.add(land)
  land.frustumCulled = false     // its points arrive after the first frame, and a bounding sphere measured empty would hide it for good
  const grid = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicMaterial({ transparent: true, opacity: 0.35 })); scene.add(grid)
  { const g = []; const seg = (a, b) => g.push(...xyz(...a, 1.0005).toArray(), ...xyz(...b, 1.0005).toArray())
    for (let lon = -180; lon < 180; lon += 30) for (let lat = -90; lat < 90; lat += 3) seg([lon, lat], [lon, lat + 3])
    for (let lat = -60; lat <= 60; lat += 30) for (let lon = -180; lon < 180; lon += 3) seg([lon, lat], [lon + 3, lat])
    grid.geometry.setAttribute('position', new THREE.Float32BufferAttribute(g, 3)) }
  // each place: its window as a small rectangle, and a dot that keeps its size on the screen
  const dots = new THREE.Points(new THREE.BufferGeometry(), new THREE.PointsMaterial({ size: 7, sizeAttenuation: false, vertexColors: true })); scene.add(dots)
  const wins = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicMaterial()); scene.add(wins)
  const mid = p => [(p.bbox[0] + p.bbox[2]) / 2, (p.bbox[1] + p.bbox[3]) / 2]
  dots.geometry.setAttribute('position', new THREE.Float32BufferAttribute(places.flatMap(p => xyz(...mid(p), 1.003).toArray()), 3))
  { const g = []; for (const p of places) { const [w, s, e, n] = p.bbox, c = [[w, s], [e, s], [e, n], [w, n]]; for (let i = 0; i < 4; i++) g.push(...xyz(...c[i], 1.002).toArray(), ...xyz(...c[(i + 1) % 4], 1.002).toArray()) }
    wins.geometry.setAttribute('position', new THREE.Float32BufferAttribute(g, 3)) }
  const probe = new THREE.Points(new THREE.BufferGeometry(), new THREE.PointsMaterial({ size: 7, sizeAttenuation: false })); probe.visible = false; probe.frustumCulled = false; scene.add(probe)
  const tip = document.createElement('div'); tip.className = 'tip'; tip.hidden = true; box.append(tip)
  const controls = new OrbitControls(camera, renderer.domElement)
  controls.enablePan = false; controls.minDistance = 1.12; controls.maxDistance = 4.4; controls.rotateSpeed = 0.5; controls.zoomSpeed = 0.7
  const look = (lon, lat, d) => { camera.position.copy(xyz(lon, lat, d)); controls.update() }
  const c0 = places.length ? [places.reduce((a, p) => a + mid(p)[0], 0) / places.length, places.reduce((a, p) => a + mid(p)[1], 0) / places.length] : [0, 20]
  look(c0[0], c0[1], 3.9)
  function paint(state, pt) {
    ball.material.color.set(css('--card')); land.material.color.set(css('--dim')); grid.material.color.set(css('--line')); wins.material.color.set(css('--accent')); probe.material.color.set(css('--flag'))
    const on = new THREE.Color(css('--accent')), off = new THREE.Color(css('--fg'))
    dots.geometry.setAttribute('color', new THREE.Float32BufferAttribute(places.flatMap(p => (!state.place || state.place === p.id ? on : off).toArray()), 3))
    probe.visible = !!pt
    if (pt) probe.geometry.setAttribute('position', new THREE.Float32BufferAttribute(xyz(pt.lon, pt.lat, 1.004).toArray(), 3))
    draw()
  }
  function draw() {
    // the scale under a dot changes as the camera comes closer: slow the turning to match
    controls.rotateSpeed = Math.max(0.05, (camera.position.length() - 1) / 2.4 * 0.5)
    renderer.render(scene, camera)
  }
  function size() { const w = box.clientWidth, h = box.clientHeight || w; renderer.setSize(w, h, false); draw() }
  controls.addEventListener('change', draw); new ResizeObserver(size).observe(box)
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => paint(api.state, api.point(api.state.q)))
  // where on the globe a pointer is, and which place's dot is nearest on the screen
  const ray = new THREE.Raycaster()
  function at(ev) {
    const r = renderer.domElement.getBoundingClientRect(), x = ev.clientX - r.left, y = ev.clientY - r.top
    ray.setFromCamera(new THREE.Vector2(x / r.width * 2 - 1, -(y / r.height) * 2 + 1), camera)
    const hit = ray.intersectObject(ball)[0]
    if (!hit) return null
    const v = hit.point.clone().normalize(), lat = Math.asin(v.y) * 180 / Math.PI, lon = Math.atan2(v.x, v.z) * 180 / Math.PI
    let best = null
    for (const p of places) {
      const s = xyz(...mid(p)); if (s.dot(camera.position) < 1) continue           // behind the limb
      s.project(camera); const d = Math.hypot((s.x + 1) / 2 * r.width - x, (1 - s.y) / 2 * r.height - y)
      if (d < 14 && (!best || d < best.d)) best = { p, d, x: (s.x + 1) / 2 * r.width, y: (1 - s.y) / 2 * r.height }
    }
    return { lat, lon, best }
  }
  let down = null
  renderer.domElement.addEventListener('pointerdown', ev => { down = [ev.clientX, ev.clientY] })
  renderer.domElement.addEventListener('pointerup', ev => {
    if (!down || Math.hypot(ev.clientX - down[0], ev.clientY - down[1]) > 4) return    // a drag, not a click
    const h = at(ev); if (!h) return
    if (h.best) api.set({ q: '', place: api.state.place === h.best.p.id ? '' : h.best.p.id })
    else api.set({ q: h.lat.toFixed(3) + ', ' + h.lon.toFixed(3), place: '' })
  })
  renderer.domElement.addEventListener('pointermove', ev => {
    const h = at(ev)
    tip.hidden = !(h && h.best)
    if (h && h.best) { tip.textContent = h.best.p.title.split(':')[0]; tip.style.left = h.best.x + 'px'; tip.style.top = h.best.y + 'px' }
    renderer.domElement.style.cursor = h && h.best ? 'pointer' : 'grab'
  })
  renderer.domElement.addEventListener('pointerleave', () => { tip.hidden = true })
  api.onchange((state, pt) => {
    const p = places.find(p => p.id === state.place)
    if (p) look(...mid(p), Math.min(camera.position.length(), 2.3))
    paint(state, pt)
  })
  { const p = places.find(p => p.id === api.state.place); if (p) look(...mid(p), 2.3) }
  size(); paint(api.state, api.point(api.state.q))
  // the outlines: rings as line segments, skipping nothing; 110 m Natural Earth is about 10,000 points
  const res = await fetch(box.dataset.outlines)
  if (res.ok) {
    const g = []
    for (const f of (await res.json()).features) {
      const polys = f.geometry.type === 'Polygon' ? [f.geometry.coordinates] : f.geometry.coordinates
      for (const poly of polys) for (const ring of poly) for (let i = 1; i < ring.length; i++) g.push(...xyz(ring[i - 1][0], ring[i - 1][1], 1.001).toArray(), ...xyz(ring[i][0], ring[i][1], 1.001).toArray())
    }
    land.geometry.setAttribute('position', new THREE.Float32BufferAttribute(g, 3)); draw()
  }
} catch (e) { box.remove(); window.esimGlobeError = String(e && e.stack || e); console.warn('globe not drawn:', e) }
