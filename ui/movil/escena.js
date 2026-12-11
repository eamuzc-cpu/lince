/* Observatorio: núcleo (Director) y un orbe por agente, cada uno en SU órbita 3D (como el mapa de escritorio).
   Vistas: '3d' (global: órbitas inclinadas que el orbe RECORRE, profundidad, pulsos con estela y chispas), 'plano' (las mismas
   órbitas en un plano, cámara en picada) y '2d' (anillos concéntricos SVG, sin animación continua; también si no hay WebGL).
   `calidad` (1–5) fija el detalle de esferas, tubos, estrellas, resolución y fps (ver `calidadInfo`): nunca quita órbitas ni
   movimiento. La cámara se encuadra con las órbitas REALES proyectadas para llenar el alto y el ancho disponibles. */
import {calidadInfo, disposicion} from '/movil/ajustes.js';

const TXT = {activo: 'trabajando', esperando: 'esperando', ayuda: 'necesita ayuda', error: 'fallo', reposo: 'en reposo', apagado: 'desactivado'};

/** «Frontend y Resúmenes» → «Frontend»; sin pasar de 14 letras. */
const corto = n => { const c = n.split(/\s+y\s+/)[0].trim(); return c.length > 14 ? c.slice(0, 13) + '…' : c; };

/** Etiqueta de un orbe. `breve`: solo el nombre corto y un punto de estado (el modelo y el estado completo salen al tocarlo). */
function etiqueta(a, tocar, breve) {
  const b = document.createElement('button');
  b.type = 'button'; b.className = 'nodo' + (breve ? ' breve' : ''); b.style.setProperty('--c', a.color); b.dataset.id = a.id;
  if (breve) {
    const punto = document.createElement('i'), nombre = document.createElement('span');
    punto.className = 'pt'; nombre.textContent = corto(a.nombre);
    b.append(punto, nombre);
  } else {
    const modelo = document.createElement('small'); modelo.className = 'mod'; modelo.textContent = a.modelo ?? '';
    b.append(a.nombre, modelo, document.createElement('small'));
  }
  b.addEventListener('click', () => tocar(a.id));
  b._a = a;
  return b;
}
const marcar = (b, e) => {
  b.dataset.e = e;
  b.setAttribute('aria-label', `${b._a.nombre}, ${b._a.modelo ?? ''}, ${TXT[e]}`);
  if (!b.classList.contains('breve')) b.lastChild.textContent = TXT[e];
};

export function crearEscena(caja, tocar, tocarSis = () => {}) {
  let agentes = [], director = '', visible = false, tres = null, plano = null, cargando = null, turno = 0, firma = '', tCalidad = 0;
  let hijosDatos = []; // los sistemas hijos (`/api/movil/sistemas`): se dibujan en el mismo universo
  const op = {vista: '3d', calidad: 3, velocidad: 1, etiquetas: 'siempre', tamano: 1, pulsos: true, rotar: true, reducir: false};
  const estados = new Map();
  const estadoDe = id => agentes.find(a => a.id === id)?.activo === false ? 'apagado' : estados.get(id) ?? 'reposo';

  function rotulado() {
    caja.dataset.etiquetas = op.etiquetas;
    caja.style.setProperty('--tam', op.tamano);
  }

  /* ---------- 2D plano: un anillo (elipse) por agente, concéntricos ---------- */
  function crear2d() {
    const raiz = document.createElement('div'); raiz.className = 'orbital2d';
    const NS = 'http://www.w3.org/2000/svg', svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('aria-hidden', 'true'); raiz.append(svg); caja.append(raiz);
    const nodos = new Map(), w = caja.clientWidth || 360, h = caja.clientHeight || 520;
    const poner = (a, x, y) => { const b = etiqueta(a, tocar, false); b.style.left = `${x}px`; b.style.top = `${y}px`; nodos.set(a.id, b); raiz.append(b); marcar(b, estadoDe(a.id)); };
    // Radio de la disposición (5…13) → fracción del espacio disponible; el eje vertical es más largo en el teléfono.
    for (const o of disposicion(agentes, director, true)) {
      const f = 0.35 + 0.65 * (o.r - 5) / 8, rx = Math.max(40, (w / 2 - 56) * f), ry = Math.max(60, (h / 2 - 70) * f);
      const el = document.createElementNS(NS, 'ellipse');
      for (const [k, v] of [['cx', w / 2], ['cy', h / 2], ['rx', rx], ['ry', ry]]) el.setAttribute(k, v);
      svg.append(el);
      const g = o.fase + 1.2; // el 1.er agente queda debajo del Director, no pegado a su etiqueta
      poner(agentes.find(a => a.id === o.id), w / 2 + Math.cos(g) * rx, h / 2 + Math.sin(g) * ry);
    }
    const d = agentes.find(a => a.id === director);
    if (d) poner(d, w / 2, h / 2);
    return {nodos, pulso: id => { if (!op.reducir && op.pulsos) nodos.get(id)?.animate([{transform: 'translate(-50%,-50%) scale(1.25)'}, {transform: 'translate(-50%,-50%) scale(1)'}], 500); }, quitar: () => raiz.remove()};
  }

  /* ---------- 3D (global o plano) ---------- */
  async function crear3d(enPlano) {
    const [THREE, {OrbitControls}, {CSS2DRenderer, CSS2DObject}] = await Promise.all([
      import('three'), import('three/addons/controls/OrbitControls.js'), import('three/addons/renderers/CSS2DRenderer.js')]);
    const Q = calidadInfo(op.calidad, agentes.length);
    const render = new THREE.WebGLRenderer({antialias: Q.detalle >= 2, alpha: true, powerPreference: Q.fps <= 30 ? 'low-power' : 'default'});
    render.setPixelRatio(Math.min(devicePixelRatio, Q.pr));
    const rotulos = new CSS2DRenderer(); rotulos.domElement.className = 'etiquetas';
    caja.append(render.domElement, rotulos.domElement);
    const escena = new THREE.Scene(), camara = new THREE.PerspectiveCamera(50, 1, 0.1, 1500);
    const control = new OrbitControls(camara, caja); // 1 dedo gira, 2 dedos acercan o alejan (sin desplazar)
    control.enablePan = false; control.enableDamping = true;

    // Con luz (calidad ≥ 3) los orbes tienen volumen; sin ella, color plano pero siempre con halo.
    const luz = Q.brillo;
    if (luz) {
      escena.add(new THREE.AmbientLight(0xffffff, 0.7));
      escena.add(new THREE.PointLight(0xffe2b0, 4, 0, 0)); // el núcleo ilumina a los orbes
    }
    const material = (color, brillo) => luz
      ? new THREE.MeshStandardMaterial({color, emissive: color, emissiveIntensity: brillo, roughness: 0.5, metalness: 0.1, transparent: true})
      : new THREE.MeshBasicMaterial({color, transparent: true});
    const esfera = (r, color, brillo = 0.3, det = Q.detalle) => new THREE.Mesh(new THREE.IcosahedronGeometry(r, det), material(color, brillo));
    const textura = (() => {
      const c = document.createElement('canvas'); c.width = c.height = 64;
      const g = c.getContext('2d'), r = g.createRadialGradient(32, 32, 0, 32, 32, 32);
      r.addColorStop(0, 'rgba(255,255,255,1)'); r.addColorStop(0.35, 'rgba(255,255,255,.35)'); r.addColorStop(1, 'rgba(255,255,255,0)');
      g.fillStyle = r; g.fillRect(0, 0, 64, 64);
      return new THREE.CanvasTexture(c);
    })();
    const halo = (color, tam, opacidad) => {
      const s = new THREE.Sprite(new THREE.SpriteMaterial({map: textura, color, transparent: true, opacity: opacidad, depthWrite: false, blending: THREE.AdditiveBlending}));
      s.scale.setScalar(tam); return s;
    };
    /** Órbita: un TUBO fino (se ve con grosor y en perspectiva; una línea de WebGL siempre mide 1 px) del color del agente. */
    const tubo = (r, kz, color, opacidad) => {
      const n = Q.anillo, pts = Array.from({length: n}, (_, i) => new THREE.Vector3(Math.cos(i / n * 2 * Math.PI) * r, 0, Math.sin(i / n * 2 * Math.PI) * r * kz));
      return new THREE.Mesh(new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts, true), n, 0.075, 4, true), new THREE.MeshBasicMaterial({color, transparent: true, opacity: opacidad, depthWrite: false}));
    };
    let estrellas = null;
    if (Q.estrellas) {
      const pos = new Float32Array(Q.estrellas * 3);
      for (let i = 0; i < pos.length; i += 3) {
        const v = new THREE.Vector3().randomDirection().multiplyScalar(40 + Math.random() * 80);
        pos.set([v.x, v.y, v.z], i);
      }
      const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.BufferAttribute(pos, 3));
      estrellas = new THREE.Points(g, new THREE.PointsMaterial({color: 0x8E999C, size: 0.18, transparent: true, opacity: 0.7}));
      escena.add(estrellas);
    }

    const w0 = caja.clientWidth || 360, h0 = caja.clientHeight || 520;
    // En vertical las órbitas se estiran a lo largo de la profundidad (con la cámara en picada llenan el alto de la pantalla).
    const kz = enPlano ? Math.min(2.6, Math.max(1, h0 / w0 * 1.2)) : Math.min(2.6, Math.max(1, h0 / w0 * 1.1));
    const sistema = new THREE.Group(); escena.add(sistema); // todo lo que se balancea suavemente
    const cuerpos = new Map(), nodos = new Map(), tocables = [], pulsos = [], chispas = [], tmp = new THREE.Vector3(), tmp2 = new THREE.Vector3();
    const R_NUCLEO = 2.3, R_ORBE = 1.05;
    let jaula = null, jaula2 = null;
    const d = agentes.find(a => a.id === director);
    if (d) {
      const g = new THREE.Group(), m = esfera(R_NUCLEO, d.color, 0.55, Q.detalle + 1);
      m.userData.id = d.id; g.add(m, halo(d.color, 15, 0.55)); sistema.add(g); tocables.push(m);
      if (Q.detalle >= 2) {
        const alambre = r => new THREE.LineSegments(new THREE.WireframeGeometry(new THREE.IcosahedronGeometry(r, 1)), new THREE.LineBasicMaterial({color: d.color, transparent: true, opacity: 0.4}));
        jaula = alambre(3.4); jaula2 = alambre(4.3); g.add(jaula, jaula2);
      }
      const b = etiqueta(d, tocar, true), o = new CSS2DObject(b); o.position.set(0, R_NUCLEO + 1.1, 0); g.add(o);
      cuerpos.set(d.id, {g, m, halo: null, orb: null, etiq: {b, o, y: R_NUCLEO + 1.1}}); nodos.set(d.id, b); marcar(b, estadoDe(d.id));
    }
    const orbitas = disposicion(agentes, director, enPlano);
    for (const o of orbitas) {
      const a = agentes.find(x => x.id === o.id);
      const grupo = new THREE.Group(); grupo.rotation.set(o.tilt, 0, o.twist); sistema.add(grupo);
      grupo.add(tubo(o.r, kz, a.color, o.critico ? 0.5 : 0.6));
      const m = esfera(R_ORBE, a.color), glow = halo(a.color, R_ORBE * 4.2, 0.5);
      m.userData.id = a.id; m.add(glow);
      const b = etiqueta(a, tocar, true), l = new CSS2DObject(b); l.position.set(0, R_ORBE + 0.9, 0); m.add(l);
      grupo.add(m); tocables.push(m);
      cuerpos.set(a.id, {g: m, m, halo: glow, orb: o, fase: o.fase, etiq: {b, o: l, y: R_ORBE + 0.9}}); nodos.set(a.id, b); marcar(b, estadoDe(a.id));
    }
    const radio = orbitas.length ? Math.max(...orbitas.map(o => o.r)) : 3;
    const colocar = c => { c.m.position.set(Math.cos(c.fase) * c.orb.r, 0, Math.sin(c.fase) * c.orb.r * kz); };
    for (const c of cuerpos.values()) if (c.orb) colocar(c);
    escena.updateMatrixWorld(true);

    /* ---------- sistemas hijos (v28): un solo universo, como el escritorio ---------- */
    const universo = new THREE.Group(); escena.add(universo); // fuera de `sistema`: no se balancean
    const ESCALA = 0.036; // el escritorio los pone a 2400–3300 u de un principal de ~350; aquí el principal mide ~13: quedan a ~90–120
    const COL_SIS = {trabajando: 0xE59A38, aprobacion: 0x4CC9B0, error: 0xD9534F, pausado: 0x8E999C, listo: 0x8E999C, inactivo: 0x5A6467};
    const E_SIS = {trabajando: 'activo', aprobacion: 'esperando', error: 'error', pausado: 'reposo', listo: 'reposo', inactivo: 'apagado'};
    const hijos = new Map();
    let focoHijo = null, modoVista = 'principal';
    const mundoDe = (s, i, n) => s.pos ? new THREE.Vector3(s.pos[0] * ESCALA, s.pos[1] * ESCALA, s.pos[2] * ESCALA)
      : new THREE.Vector3(Math.cos(i / n * 2 * Math.PI) * 100, 0, Math.sin(i / n * 2 * Math.PI) * 100);
    const etiquetasHijos = () => { for (const [id, x] of hijos) x.etiq.b.classList.toggle('oculto', !(modoVista === 'todos' || focoHijo === id)); };
    const quitarHijo = x => {
      universo.remove(x.g); const k = tocables.indexOf(x.m); if (k >= 0) tocables.splice(k, 1);
      x.g.traverse(o => { o.geometry?.dispose(); o.material?.dispose(); }); x.etiq.b.remove();
    };
    /** Pone, actualiza o quita estrellas para que coincidan con `lista`. Con calidad 1 sin halo ni sondas. */
    function ponerHijos(lista) {
      const ids = new Set(lista.map(s => s.id));
      for (const [id, x] of hijos) if (!ids.has(id)) { quitarHijo(x); hijos.delete(id); }
      lista.forEach((s, i) => {
        const color = COL_SIS[s.estado] ?? COL_SIS.inactivo, firmaEq = s.equipo.map(e => e.id + e.detenido).join();
        let x = hijos.get(s.id);
        if (x && x.firmaEq !== firmaEq) { quitarHijo(x); hijos.delete(s.id); x = null; }
        if (!x) {
          const g = new THREE.Group(); g.position.copy(mundoDe(s, i, lista.length)); universo.add(g);
          const m = esfera(2.2, color, 0.9, Math.min(3, Q.detalle + 1)); m.userData = {id: s.id, hijo: true}; g.add(m); tocables.push(m);
          const hl = Q.detalle >= 1 ? halo(color, 20, 0.7) : null; if (hl) m.add(hl);
          const sondas = Q.detalle >= 1 ? s.equipo.slice(0, 8).map((e, k) => {
            const pivote = new THREE.Group(); pivote.rotation.set(0.4 + k * 0.5, k, 0.2 * k); g.add(pivote);
            const sm = esfera(0.55, e.detenido ? COL_SIS.inactivo : color, 0.4, 0); pivote.add(sm);
            const sonda = {sm, r: 5 + k * 0.9, fase: k * 1.7, per: 7 + k * 2};
            sm.position.set(Math.cos(sonda.fase) * sonda.r, 0, Math.sin(sonda.fase) * sonda.r);
            return sonda;
          }) : [];
          const a = {id: s.id, nombre: s.nombre, color: '#' + color.toString(16).padStart(6, '0'), modelo: ''};
          const b = etiqueta(a, tocarSis, true), o = new CSS2DObject(b); o.position.set(0, 3.8, 0); g.add(o);
          x = {g, m, hl, sondas, etiq: {b, o}, firmaEq}; hijos.set(s.id, x);
        }
        x.estado = s.estado;
        x.m.material.color.setHex(color); if (x.m.material.emissive) { x.m.material.emissive.setHex(color); x.m.material.emissiveIntensity = ['trabajando', 'aprobacion', 'error'].includes(s.estado) ? 0.9 : 0.3; }
        if (x.hl) x.hl.material.color.setHex(color);
        marcar(x.etiq.b, E_SIS[s.estado] ?? 'apagado');
      });
      etiquetasHijos();
    }
    ponerHijos(hijosDatos);

    const medir = () => {
      const w = caja.clientWidth, h = caja.clientHeight;
      if (!w || !h) return;
      render.setSize(w, h); rotulos.setSize(w, h); camara.aspect = w / h;
      camara.fov = w < h ? 58 : 50; camara.updateProjectionMatrix();
    };
    /** Muestras de las órbitas con el balanceo en sus extremos: lo que tiene que caber en pantalla. */
    const muestras = () => {
      const pts = [];
      for (const swing of [-0.3, 0, 0.3]) {
        sistema.rotation.y = swing; sistema.updateMatrixWorld(true);
        for (const c of cuerpos.values()) {
          if (!c.orb) continue;
          const grupo = c.m.parent;
          for (let i = 0; i < 24; i++) {
            const q = i / 24 * 2 * Math.PI;
            pts.push(new THREE.Vector3(Math.cos(q) * c.orb.r, 0, Math.sin(q) * c.orb.r * kz).applyMatrix4(grupo.matrixWorld));
          }
        }
      }
      sistema.rotation.y = 0; sistema.updateMatrixWorld(true);
      return pts;
    };
    // Encuadre: se acerca o aleja la cámara hasta que las órbitas proyectadas ocupen el ancho y el alto (menos el margen de las
    // etiquetas). Con `reiniciar` además vuelve al ángulo de partida (doble toque); si no, conserva el ángulo que dejó el dedo.
    const encuadrar = (reiniciar, extra = null) => {
      const w = caja.clientWidth || w0, h = caja.clientHeight || h0;
      const alto = enPlano ? 1.25 : 0.95, dir = new THREE.Vector3();
      if (reiniciar || !control._vista) dir.set(0, Math.sin(alto), Math.cos(alto)); else dir.copy(camara.position).normalize();
      control.target.set(0, 0, 0);
      const pts = extra ?? muestras(); let dist = Math.max(extra ? 150 : 20, camara.position.length() || 60);
      for (let i = 0; i < 8; i++) {
        camara.position.copy(dir).multiplyScalar(dist); camara.lookAt(0, 0, 0); camara.updateMatrixWorld(true); camara.updateProjectionMatrix();
        let mx = 0, my = 0;
        for (const p of pts) { tmp.copy(p).project(camara); mx = Math.max(mx, Math.abs(tmp.x)); my = Math.max(my, Math.abs(tmp.y)); }
        const f = Math.max(mx / (1 - 34 / w), my / (1 - 22 / h));
        if (Math.abs(f - 1) < 0.01) break;
        dist *= f;
      }
      control._vista = true;
      control.minDistance = dist * 0.45; control.maxDistance = dist * 1.7;
      control.update();
    };
    const ro = new ResizeObserver(() => { medir(); if (modoVista === 'principal') encuadrar(false); }); ro.observe(caja); medir(); encuadrar(true);

    /* Vuelo de cámara entre encuadres (principal, todos, un sistema). Con «Reducido» o sin dibujar, salta de una vez. */
    let vuelo = null, corriendo = false;
    const aplicarPose = p => { camara.position.copy(p.p); control.target.copy(p.t); control.minDistance = p.min; control.maxDistance = p.max; control.update(); };
    const poseEncuadre = (reiniciar, pts) => {
      const p0 = camara.position.clone(), t0 = control.target.clone();
      encuadrar(reiniciar, pts);
      const pose = {p: camara.position.clone(), t: control.target.clone(), min: control.minDistance, max: control.maxDistance};
      camara.position.copy(p0); control.target.copy(t0);
      return pose;
    };
    const volarA = pose => {
      if (op.reducir || !corriendo) { vuelo = null; aplicarPose(pose); return; }
      control.minDistance = 0.1; control.maxDistance = 5000; // durante el vuelo el control no recorta la distancia
      vuelo = {t: 0, p0: camara.position.clone(), t0: control.target.clone(), pose};
    };

    // Toque en un orbe (abre su hoja): solo si el dedo no se movió. Doble toque en el vacío: recentrar.
    const rayo = new THREE.Raycaster(), punto = new THREE.Vector2();
    let abajo = null, ultimo = 0, tVer = 0;
    const alBajar = e => { abajo = {x: e.clientX, y: e.clientY, t: performance.now()}; };
    const alSubir = e => {
      if (!abajo || e.target.closest('.nodo') || Math.hypot(e.clientX - abajo.x, e.clientY - abajo.y) > 10 || performance.now() - abajo.t > 500) return;
      const r = caja.getBoundingClientRect();
      punto.set((e.clientX - r.left) / r.width * 2 - 1, -(e.clientY - r.top) / r.height * 2 + 1);
      rayo.setFromCamera(punto, camara);
      const hit = rayo.intersectObjects(tocables)[0];
      if (hit) {
        const id = hit.object.userData.id;
        if (hit.object.userData.hijo) tocarSis(id);
        else if (op.etiquetas === 'tocar') { const b = nodos.get(id); b.classList.add('ver'); clearTimeout(tVer); tVer = setTimeout(() => b.classList.remove('ver'), 3000); }
        else tocar(id);
      } else if (performance.now() - ultimo < 350) encuadrar(true);
      ultimo = performance.now();
    };
    caja.addEventListener('pointerdown', alBajar); caja.addEventListener('pointerup', alSubir);

    /** Pulso de orden/resultado: una cabeza y una estela de esferas cada vez más chicas. Al llegar a un agente, chispas. */
    const soltar = o => { escena.remove(o); o.traverse(x => { x.geometry?.dispose(); x.material?.dispose(); }); };
    const crearPulso = (id, vuelta) => {
      const g = new THREE.Group(), color = vuelta ? 0x4CC9B0 : 0xE59A38;
      for (let j = 0; j <= Q.estela; j++) {
        const m = new THREE.Mesh(new THREE.IcosahedronGeometry(0.55 * (1 - j / (Q.estela + 2)), 1), new THREE.MeshBasicMaterial({color, transparent: true, opacity: 1 - j / (Q.estela + 1)})); g.add(m);
      }
      escena.add(g); pulsos.push({g, id, vuelta, k: 0});
    };
    const chispar = id => {
      const c = cuerpos.get(id); if (!c) return;
      const n = Q.detalle >= 2 ? 14 : 6, pos = new Float32Array(n * 3), vel = [];
      for (let i = 0; i < n; i++) vel.push(new THREE.Vector3().randomDirection().multiplyScalar(3 + Math.random() * 3));
      const geo = new THREE.BufferGeometry(); geo.setAttribute('position', new THREE.BufferAttribute(pos, 3));
      const pts = new THREE.Points(geo, new THREE.PointsMaterial({color: 0xE59A38, size: 3, sizeAttenuation: false, transparent: true, opacity: 1}));
      c.m.getWorldPosition(tmp); pts.position.copy(tmp); escena.add(pts); chispas.push({pts, vel, t: 0});
    };

    /**
     * Etiquetas sin encimarse: en orden de prioridad (Director, orbes trabajando, los más cercanos) cada una prueba ir arriba y
     * luego debajo de su orbe; si choca con otra ya puesta, o con el núcleo estando detrás de él, se oculta (sigue tocable el orbe).
     */
    const colocarEtiquetas = () => {
      const W = caja.clientWidth, H = caja.clientHeight; if (!W || !H) return;
      camara.updateMatrixWorld();
      const lista = [...cuerpos.entries()].filter(([, c]) => c.etiq).map(([id, c]) => {
        c.m.getWorldPosition(tmp); const dist = camara.position.distanceTo(tmp), e = estadoDe(id);
        const b = c.etiq.b; b._w ||= b.offsetWidth; b._h ||= b.offsetHeight;
        const prio = c.orb ? (e === 'activo' || e === 'ayuda' || e === 'error' ? 1 : 3) + dist / 500 - (b._visto ? 0.2 : 0) : 0;
        return {c, dist, prio, w: b._w || 70, h: b._h || 20};
      }).sort((a, b) => a.prio - b.prio);
      const puestas = [], nuc = cuerpos.get(director);
      let nucCaja = null, dNuc = 0;
      if (nuc) {
        nuc.m.getWorldPosition(tmp2); dNuc = camara.position.distanceTo(tmp2);
        tmp.copy(tmp2).project(camara);
        const x = (tmp.x * 0.5 + 0.5) * W, y = (-tmp.y * 0.5 + 0.5) * H, r = R_NUCLEO / (dNuc * Math.tan(camara.fov * Math.PI / 360)) * H / 2;
        nucCaja = [x - r, y - r, x + r, y + r];
      }
      const choca = (a, b) => a[0] < b[2] + 2 && a[2] > b[0] - 2 && a[1] < b[3] + 2 && a[3] > b[1] - 2;
      for (const it of lista) {
        const {c} = it; let ok = false;
        for (const signo of [1, -1]) {
          tmp.set(0, signo * c.etiq.y, 0); c.m.localToWorld(tmp); tmp.project(camara);
          const x = (tmp.x * 0.5 + 0.5) * W, y = (-tmp.y * 0.5 + 0.5) * H, cj = [x - it.w / 2, y - it.h / 2, x + it.w / 2, y + it.h / 2];
          if (cj[0] < 2 || cj[2] > W - 2 || cj[1] < 2 || cj[3] > H - 2) continue;
          if (puestas.some(q => choca(cj, q))) continue;
          if (c.orb && nucCaja && it.dist > dNuc && choca(cj, nucCaja)) continue; // detrás del núcleo
          c.etiq.o.position.y = signo * c.etiq.y; puestas.push(cj); ok = true; break;
        }
        c.etiq.b._visto = ok;
        c.etiq.b.classList.toggle('oculto', !ok);
      }
    };

    let t = 0, antes = 0, cuadro = 0;
    const paso = ms => {
      if (ms - antes < 1000 / Q.fps - 2) return;
      const dt = Math.min(0.1, (ms - antes) / 1000 || 0); antes = ms; t += dt; cuadro++;
      const giro = op.reducir ? 0 : op.velocidad;
      if (estrellas) estrellas.rotation.y += dt * 0.008 * giro;
      if (jaula && !op.reducir) { jaula.rotation.y += dt * 0.25 * giro; jaula.rotation.x -= dt * 0.15 * giro; jaula2.rotation.y -= dt * 0.18 * giro; }
      sistema.rotation.y = op.rotar && !op.reducir ? Math.sin(t * 0.18) * 0.3 : 0; // balanceo suave en vez de giro completo: el encuadre sigue valiendo
      escena.updateMatrixWorld(true);
      const dCam = camara.position.length();
      for (const [id, c] of cuerpos) {
        const e = estadoDe(id);
        if (c.orb) { c.fase += dt * giro * (Math.PI * 2 / c.orb.periodo) * (e === 'activo' ? 3 : 1); colocar(c); }
        const apagado = e === 'reposo' || e === 'apagado';
        // Profundidad: lo cercano se ve un poco más grande y opaco; lo lejano, más chico y tenue.
        c.m.getWorldPosition(tmp);
        const prof = c.orb ? Math.max(0.72, Math.min(1.3, dCam / camara.position.distanceTo(tmp))) : 1;
        const latido = e === 'activo' ? 1 + 0.18 * Math.sin(t * 6) : e === 'error' || e === 'ayuda' ? 1 + 0.12 * Math.sin(t * 10) : 1;
        c.m.scale.setScalar((op.reducir ? 1 : latido) * prof);
        const base = e === 'apagado' ? 0.25 : apagado ? 0.8 : 1;
        const m = c.m.material;
        m.opacity = base * (c.orb ? 0.55 + 0.45 * Math.min(1, prof / 1.05) : 1);
        if (m.emissiveIntensity !== undefined) m.emissiveIntensity = e === 'activo' ? 0.8 + 0.4 * Math.sin(t * 6) : e === 'apagado' ? 0.02 : c.orb ? 0.3 : 0.55;
        if (c.halo) c.halo.material.opacity = e === 'apagado' ? 0.06 : e === 'activo' ? 0.8 + 0.2 * Math.sin(t * 6) : e === 'esperando' ? 0.35 + 0.3 * Math.sin(t * 3) : apagado ? 0.35 : 0.8;
        if (e === 'apagado' && c.orb) m.color.setRGB(0.35, 0.37, 0.38);
      }
      for (let i = pulsos.length - 1; i >= 0; i--) {
        const p = pulsos[i]; p.k += dt * 1.4;
        const c = cuerpos.get(p.id);
        if (!c || p.k >= 1.2) { if (c && !p.vuelta) chispar(p.id); soltar(p.g); pulsos.splice(i, 1); continue; }
        c.m.getWorldPosition(tmp);
        p.g.children.forEach((m, j) => {
          const k = Math.max(0, Math.min(1, p.k - j * 0.05)), e = k * k * (3 - 2 * k);
          m.position.copy(tmp).multiplyScalar(p.vuelta ? 1 - e : e);
        });
      }
      for (let i = chispas.length - 1; i >= 0; i--) {
        const s = chispas[i]; s.t += dt;
        if (s.t > 0.6) { soltar(s.pts); chispas.splice(i, 1); continue; }
        const a = s.pts.geometry.attributes.position;
        s.vel.forEach((v, j) => a.setXYZ(j, v.x * s.t, v.y * s.t, v.z * s.t));
        a.needsUpdate = true; s.pts.material.opacity = 1 - s.t / 0.6;
      }
      for (const x of hijos.values()) {
        const e = x.estado, vivo = op.reducir ? 0 : 1;
        x.m.scale.setScalar(1 + vivo * (e === 'trabajando' ? 0.12 * Math.sin(t * 5) : e === 'aprobacion' || e === 'error' ? 0.1 * Math.sin(t * 8) : 0));
        if (x.hl) x.hl.material.opacity = e === 'inactivo' ? 0.12 : 0.5 + vivo * 0.2 * Math.sin(t * 3);
        for (const s of x.sondas) { s.fase += dt * giro * (Math.PI * 2 / s.per) * (e === 'trabajando' ? 3 : 1); s.sm.position.set(Math.cos(s.fase) * s.r, 0, Math.sin(s.fase) * s.r); }
      }
      if (vuelo) {
        vuelo.t = Math.min(1, vuelo.t + dt / 0.9); const k = vuelo.t * vuelo.t * (3 - 2 * vuelo.t);
        camara.position.lerpVectors(vuelo.p0, vuelo.pose.p, k); control.target.lerpVectors(vuelo.t0, vuelo.pose.t, k);
        if (vuelo.t >= 1) { aplicarPose(vuelo.pose); vuelo = null; }
      }
      control.update();
      if (cuadro % 2 === 0) colocarEtiquetas();
      render.render(escena, camara); rotulos.render(escena, camara);
    };
    return {
      nodos,
      /** Para las pruebas: cuánto del ancho y del alto ocupan las órbitas proyectadas (0–1) con la cámara actual. */
      diag: () => { const pts = muestras(); let mx = 0, my = 0; camara.updateMatrixWorld(true); for (const p of pts) { tmp.copy(p).project(camara); mx = Math.max(mx, Math.abs(tmp.x)); my = Math.max(my, Math.abs(tmp.y)); } return {ancho: mx, alto: my}; },
      activar: on => { corriendo = on; antes = performance.now(); render.setAnimationLoop(on ? paso : null); if (on) { medir(); if (modoVista === 'principal') encuadrar(false); } },
      hijos: ponerHijos,
      /** `principal`, `todos` o el id de un sistema. Devuelve false si no hay a dónde volar (id desconocido). */
      volar: id => {
        if (id === 'principal') { modoVista = 'principal'; focoHijo = null; etiquetasHijos(); volarA(poseEncuadre(true)); return true; }
        if (id === 'todos') {
          modoVista = 'todos'; focoHijo = null; etiquetasHijos();
          const pts = [...muestras()], d = new THREE.Vector3(5, 0, 5);
          for (const x of hijos.values()) pts.push(x.g.position.clone().add(d), x.g.position.clone().sub(d));
          volarA(poseEncuadre(true, pts)); return true;
        }
        const x = hijos.get(id); if (!x) return false;
        modoVista = 'hijo'; focoHijo = id; etiquetasHijos();
        const t = x.g.position.clone();
        volarA({p: t.clone().addScaledVector(new THREE.Vector3(0, 0.55, 1).normalize(), 42), t, min: 9, max: 100}); return true;
      },
      /** Para las pruebas: dónde está la cámara y qué mira. */
      camara: () => ({p: camara.position.toArray(), t: control.target.toArray(), modo: modoVista, foco: focoHijo, hijos: hijos.size, sondas: [...hijos.values()].reduce((n, x) => n + x.sondas.length, 0)}),
      pulso: (id, vuelta) => { if (!op.reducir && op.pulsos && cuerpos.has(id)) crearPulso(id, vuelta); },
      quitar: () => {
        render.setAnimationLoop(null); ro.disconnect(); control.dispose(); clearTimeout(tVer);
        caja.removeEventListener('pointerdown', alBajar); caja.removeEventListener('pointerup', alSubir);
        escena.traverse(o => { o.geometry?.dispose(); o.material?.dispose(); });
        textura.dispose(); render.dispose(); render.forceContextLoss(); render.domElement.remove(); rotulos.domElement.remove();
      },
    };
  }

  async function rehacer() {
    const mio = ++turno;
    await cargando?.catch(() => {});
    if (mio !== turno) return;
    tres?.quitar(); plano?.quitar(); tres = plano = null;
    if (!visible || !agentes.length) return; // sin mapa a la vista no se gasta GPU ni se crea nada
    if (op.vista !== '2d') {
      try {
        cargando = crear3d(op.vista === 'plano'); const t = await cargando;
        if (mio !== turno) { t.quitar(); return; }
        tres = t; tres.activar(visible); return;
      } catch (e) { console.warn('sin WebGL, uso 2D', e); caja.replaceChildren(); }
    }
    plano = crear2d();
  }

  return {
    poner(lista, dir) {
      const f = JSON.stringify(lista.map(a => [a.id, a.nombre, a.modelo, a.color, a.activo, a.critico]));
      director = dir; agentes = lista;
      if (f !== firma) { firma = f; estados.clear(); rehacer(); }
    },
    estado(id, e) { estados.set(id, e); const b = (tres ?? plano)?.nodos.get(id); if (b) marcar(b, estadoDe(id)); },
    pulso(id, vuelta) { (tres ?? plano)?.pulso(id, vuelta); },
    diag: () => tres?.diag(),
    camara: () => tres?.camara() ?? null,
    /** Los sistemas hijos con sus subagentes; en 2D y sin WebGL solo se guardan (las fichas se abren desde la barra). */
    sistemas(lista) { hijosDatos = lista; tres?.hijos(lista); },
    /** `principal`, `todos` o un id de sistema. false si la cámara no puede volar (2D, sin WebGL o id desconocido). */
    volar(id) { return !!tres?.volar(id); },
    configurar(nuevas) {
      const {vista, calidad} = op;
      Object.assign(op, nuevas); rotulado();
      if (op.vista !== vista) rehacer();
      else if (op.calidad !== calidad && op.vista !== '2d') { clearTimeout(tCalidad); tCalidad = setTimeout(rehacer, 200); } // el deslizador no rehace en cada paso
    },
    /** Fuera de la pestaña o con la app en segundo plano no se dibuja. */
    visible(v) {
      visible = v;
      if (tres) tres.activar(v);
      else if (v && !plano) rehacer();
    },
    destruir() { turno++; clearTimeout(tCalidad); visible = false; tres?.quitar(); plano?.quitar(); tres = plano = null; cargando?.then(t => t.quitar()).catch(() => {}); },
  };
}
