// The Earth, turning slowly, half off the right edge of the page, with a light at each place held: the globe of
// the esimv1 front page (web/src/lib/HeroGlobe.svelte in anselm/esimv1, itself from the orbital-sim site). It sits
// behind the page and takes no clicks. When a place is chosen, or a point is searched, the globe turns to show it.
// The picture, view/earth.jpg, is NASA's Blue Marble, in the public domain. Without three.js or WebGL the globe is
// left out and the page works the same.
const box = document.getElementById('globe')
try {
  const THREE = await import('three')
  const api = window.esimData, places = api.places
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true })
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2)); box.append(renderer.domElement)
  const scene = new THREE.Scene(), camera = new THREE.PerspectiveCamera(45, 1, 0.1, 100)
  camera.position.set(0, 0.3, 3.2); camera.lookAt(0, 0, 0)
  scene.add(new THREE.AmbientLight(0xffffff, 0.12))
  const sun = new THREE.DirectionalLight(0xffffff, 1.8); sun.position.set(-5, 2, 2); scene.add(sun)
  const tilt = new THREE.Group(); tilt.rotation.z = 23.4 * Math.PI / 180; scene.add(tilt)     // the Earth's axial tilt
  const xyz = (lat, lon, r = 1) => { const phi = (90 - lat) * Math.PI / 180, th = (lon + 180) * Math.PI / 180; return new THREE.Vector3(-r * Math.sin(phi) * Math.cos(th), r * Math.cos(phi), r * Math.sin(phi) * Math.sin(th)) }
  const tex = new THREE.TextureLoader().load(box.dataset.earth); tex.colorSpace = THREE.SRGBColorSpace
  const globe = new THREE.Mesh(new THREE.SphereGeometry(1, 64, 64), new THREE.MeshStandardMaterial({ map: tex, roughness: 0.9, metalness: 0 }))
  tilt.add(globe)
  tilt.add(new THREE.Mesh(new THREE.SphereGeometry(1.02, 64, 64), new THREE.MeshBasicMaterial({ color: 0x2266cc, side: THREE.BackSide, transparent: true, opacity: 0.28, depthWrite: false, blending: THREE.AdditiveBlending })))
  // a light at each place: a small bright core in a red halo; the chosen place's grows, the others dim
  const mid = p => [(p.bbox[1] + p.bbox[3]) / 2, (p.bbox[0] + p.bbox[2]) / 2]              // lat, lon
  const dotGeo = new THREE.SphereGeometry(0.02, 12, 12), haloGeo = new THREE.SphereGeometry(0.045, 12, 12)
  const lights = places.map(p => {
    const g = new THREE.Group(); g.position.copy(xyz(...mid(p), 1.012))
    const halo = new THREE.Mesh(haloGeo, new THREE.MeshBasicMaterial({ color: 0xff6a4d, transparent: true, opacity: 0.35, depthWrite: false }))
    const core = new THREE.Mesh(dotGeo, new THREE.MeshBasicMaterial({ color: 0xffe2a0, transparent: true, opacity: 0.95 }))
    g.add(halo, core); globe.add(g); return { p, g, halo, core }
  })
  const probe = new THREE.Mesh(new THREE.SphereGeometry(0.022, 12, 12), new THREE.MeshBasicMaterial({ color: 0xffffff })); probe.visible = false; globe.add(probe)
  // the turn that brings a longitude to the middle of the visible half (the half left of the page's right edge)
  const facing = lon => { const v = xyz(0, lon); return -40 * Math.PI / 180 - Math.atan2(v.x, v.z) }
  const home = places.length ? places.reduce((a, p) => a + mid(p)[1], 0) / places.length : -100
  globe.rotation.y = facing(home)
  let target = null                                                                          // a turn to ease to, or none: drift
  api.onchange((state, pt) => {
    const sel = places.find(p => p.id === state.place)
    for (const l of lights) { const on = !sel || l.p === sel; l.g.scale.setScalar(sel && on ? 1.7 : 1); l.core.material.opacity = on ? 0.95 : 0.35; l.halo.material.opacity = on ? 0.35 : 0.1 }
    probe.visible = !!pt; if (pt) probe.position.copy(xyz(pt.lat, pt.lon, 1.014))
    target = sel ? facing(mid(sel)[1]) : pt ? facing(pt.lon) : null
  })
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches
  let visible = true
  const tick = () => {
    requestAnimationFrame(tick); if (!visible) return
    if (target !== null) {
      const d = Math.atan2(Math.sin(target - globe.rotation.y), Math.cos(target - globe.rotation.y))   // the short way round
      globe.rotation.y += still ? d : d * 0.06
    } else if (!still) globe.rotation.y += 0.0003                                             // about six minutes a turn
    renderer.render(scene, camera)
  }
  const size = () => { const w = box.clientWidth, h = box.clientHeight; camera.aspect = w / h; camera.updateProjectionMatrix(); renderer.setSize(w, h, false) }
  new ResizeObserver(size).observe(box); size()
  document.addEventListener('visibilitychange', () => { visible = !document.hidden })
  api.set({})                                                                                 // show the address's own filter on the globe
  tick()
} catch (e) { box.remove(); window.esimGlobeError = String(e && e.stack || e); console.warn('globe not drawn:', e) }
