/* Observatorio del teléfono. Vistas: '3d' (la misma escena del escritorio, con sus propios módulos), 'plano' (las mismas
   órbitas en un plano, cámara en picada) y '2d' (anillos concéntricos SVG, sin animación continua; también si no hay WebGL).
   `calidad` (1–5) fija resolución, fps y adornos (ver `calidadInfo`); baja sola si el teléfono no alcanza. */
import {calidadInfo, disposicion} from '/movil/ajustes.js';

/** Estado corto del teléfono → el que entienden los módulos 3D del escritorio. */
const AL_PC = {activo: 'trabajando', esperando: 'esperando', ayuda: 'necesita_ayuda', error: 'fallo', reposo: 'inactivo', apagado: 'inactivo'};
/** El `h` mínimo que piden esos módulos para sus etiquetas. */
function crear(tag, {class: clase, text, ...attrs} = {}, ...hijos) {
  const e = document.createElement(tag);
  if (clase) e.className = clase;
  if (text !== undefined) e.textContent = text;
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  e.append(...hijos);
  return e;
}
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

  /* ---------- 3D: la MISMA escena del escritorio (v2.1), montada con sus módulos. Aquí solo vive lo propio del teléfono:
     encuadre vertical, toque con margen de dedo, etiquetas que no se enciman y calidad que baja sola. ---------- */
  async function crear3d(enPlano) {
    const [THREE, {OrbitControls}, {CSS2DRenderer, CSS2DObject}, {crearSistemaSolar}, {crearHijos}, {crearAsteroides}, {crearMotas, glowTextura, aroTextura}] = await Promise.all([
      import('three'), import('three/addons/controls/OrbitControls.js'), import('three/addons/renderers/CSS2DRenderer.js'),
      import('/sistema-solar.js'), import('/hijos.js'), import('/asteroides.js'), import('/motas3d.js')]);
    const Q = calidadInfo(op.calidad, agentes.length);
    let calidad = op.calidad, pr = Math.min(devicePixelRatio, Q.pr); // bajan solas si el teléfono no llega a los fps
    const reducirEf = () => op.reducir;
    const M = {t: 0, efectos: {}, calidadEscena: () => calidad, nivel: () => calidad <= 2 ? 1 : calidad >= 4 ? 3 : 2};

    const render = new THREE.WebGLRenderer({antialias: Q.detalle >= 2, alpha: true, powerPreference: Q.fps <= 30 ? 'low-power' : 'default'});
    render.setPixelRatio(pr);
    const rotulos = new CSS2DRenderer(); rotulos.domElement.className = 'etiquetas';
    caja.append(render.domElement, rotulos.domElement);
    const escena = new THREE.Scene(), camara = new THREE.PerspectiveCamera(50, 1, 2, 30000);
    const control = new OrbitControls(camara, caja); // 1 dedo gira, 2 dedos acercan o alejan (sin desplazar)
    Object.assign(control, {enablePan: false, enableDamping: true, dampingFactor: .06, autoRotateSpeed: .6});
    let tocando = 0;
    control.addEventListener('start', () => { tocando = Infinity; });
    control.addEventListener('end', () => { tocando = performance.now() + 4000; });

    escena.add(new THREE.AmbientLight(0xffffff, 1.1));
    const luz = new THREE.DirectionalLight(0xffffff, 1.6); luz.position.set(150, 250, 200); escena.add(luz);
    const glow = glowTextura(THREE), aroTex = aroTextura(THREE);
    const halo = (color, escala, opacidad) => {
      const s = new THREE.Sprite(new THREE.SpriteMaterial({map: glow, color, transparent: true, opacity: opacidad, blending: THREE.AdditiveBlending, depthWrite: false}));
      s.scale.setScalar(escala); return s;
    };
    let estrellas = null, cielo = null;
    if (Q.estrellas) {
      const pos = new Float32Array(Q.estrellas * 3), v = new THREE.Vector3();
      for (let i = 0; i < pos.length; i += 3) v.randomDirection().multiplyScalar(650 + Math.random() * 500).toArray(pos, i);
      const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.BufferAttribute(pos, 3));
      estrellas = new THREE.Points(g, new THREE.PointsMaterial({color: 0x8E999C, size: 1.6, sizeAttenuation: false, transparent: true, opacity: .55})); escena.add(estrellas);
    }
    if (calidad >= 3) { // la Vía Láctea del PC (la de 8K se queda en el PC)
      const tex = new THREE.TextureLoader().load('/assets/espacio/cielo.webp', () => { cielo.visible = calidad >= 3; }); tex.colorSpace = THREE.SRGBColorSpace;
      cielo = new THREE.Mesh(new THREE.SphereGeometry(8000, 48, 24), new THREE.MeshBasicMaterial({map: tex, side: THREE.BackSide, transparent: true, opacity: .6, depthWrite: false, depthTest: false}));
      cielo.renderOrder = -10; cielo.frustumCulled = false; cielo.visible = false; escena.add(cielo);
    }
    const reja = new THREE.PolarGridHelper(300, 16, 6, 96, 0x273033, 0x273033);
    reja.position.y = -110; reja.material.transparent = true; reja.material.opacity = .4; escena.add(reja);

    const motas = crearMotas(THREE, escena, M), nodos = new Map();
    // Un solo contexto para todo: `D_REF` se ajusta al encuadrar y la usan las etiquetas del principal y de los sistemas.
    const base = {THREE, CSS2DObject, camera: camara, h: crear, M, halo, aroTex, mota: motas.mota, reducir: reducirEf, D_REF: 900, scene: escena,
      elegir: tocarSis, ficha: tocarSis, colorModelo: () => null, nombreModelo: m => m ?? '', verArchivados: () => false};
    base.asteroides = crearAsteroides({THREE, padre: escena, max: 40, reducir: reducirEf});
    const dir = agentes.find(a => a.id === director), resto = agentes.filter(a => a.id !== director);
    // Órbitas más juntas que en el PC: la pantalla es angosta y así los planetas se ven del mismo tamaño relativo.
    const n = resto.filter(a => !a.critico).length, paso0 = n > 1 ? Math.min(34, 150 / (n - 1)) : 0;
    const sol = crearSistemaSolar(base, {padre: escena, centro: new THREE.Vector3(), id: director, color: 0xE59A38, escMin: .8,
      radios: {r0: 74, paso: paso0, rc: 74 + paso0 * Math.max(0, n - 1) + 26, pc: 20, planeta: 1.6},
      etiqueta: (a, esDir) => { const x = esDir ? dir ?? {id: director, nombre: 'Director', color: '#E59A38'} : a, b = etiqueta(x, tocar, true); nodos.set(x.id, b); return b; }, agentes: resto});
    if (enPlano) for (const nd of sol.nodos.values()) nd.orbita.rotation.set(0, 0, 0);
    for (const [id, b] of nodos) marcar(b, estadoDe(id));
    const hijos = crearHijos(base);
    const ponerHijos = lista => hijos.actualizar(lista.map((s, i) => ({...s, equipo: calidad >= 2 ? s.equipo : [],
      pos: s.pos ?? [Math.cos(i / lista.length * 6.2832) * 2600, 0, Math.sin(i / lista.length * 6.2832) * 2600]})));
    ponerHijos(hijosDatos);

    /* ---------- encuadre ---------- */
    const v = new THREE.Vector3(), w2 = new THREE.Vector3(), EJE_Y = new THREE.Vector3(0, 1, 0);
    let focoHijo = null, modoVista = 'principal', vuelo = null, corriendo = false, quieta = true;
    const medir = () => {
      const w = caja.clientWidth, h = caja.clientHeight;
      if (!w || !h) return;
      render.setSize(w, h); rotulos.setSize(w, h); camara.aspect = w / h; camara.fov = w < h ? 58 : 45; camara.updateProjectionMatrix();
    };
    /** Las órbitas de un sistema, giradas en 8 rumbos: lo que tiene que caber aunque la cámara rote. */
    const muestras = s => {
      const pts = []; s.grupo.updateMatrixWorld(true);
      for (const nd of s.nodos.values()) for (let i = 0; i < 16; i++) {
        const q = i / 16 * 6.2832; v.set(Math.cos(q) * nd.r, 0, Math.sin(q) * nd.r).applyMatrix4(nd.orbita.matrixWorld).sub(s.centro);
        for (let k = 0; k < 8; k++) pts.push(v.clone().applyAxisAngle(EJE_Y, k / 8 * 6.2832));
      }
      if (!pts.length) pts.push(new THREE.Vector3(70, 0, 0), new THREE.Vector3(-70, 0, 0));
      return pts;
    };
    const sonda = new THREE.PerspectiveCamera();
    /** Distancia a la que `pts` (relativos a `centro`) llenan la pantalla mirando desde `rumbo`. */
    const distancia = (centro, pts, rumbo) => {
      const w = caja.clientWidth || 360, h = caja.clientHeight || 520; let dist = 900;
      sonda.copy(camara);
      for (let i = 0; i < 10; i++) {
        sonda.position.copy(centro).addScaledVector(rumbo, dist); sonda.lookAt(centro); sonda.updateMatrixWorld(true);
        let mx = 0, my = 0;
        for (const p of pts) { w2.copy(p).add(centro).project(sonda); mx = Math.max(mx, Math.abs(w2.x)); my = Math.max(my, Math.abs(w2.y)); }
        const f = Math.max(mx / (1 - 34 / w), my / (1 - 40 / h));
        if (Math.abs(f - 1) < .01) break;
        dist *= f;
      }
      return dist;
    };
    const rumboDe = alza => new THREE.Vector3(0, Math.sin(alza), Math.cos(alza));
    const alzaBase = () => enPlano ? 1.25 : caja.clientHeight > caja.clientWidth ? .82 : .6; // en vertical, más en picada: llena el alto
    /** Pose de cada vista; null si no hay nada que ver ahí. */
    const pose = id => {
      if (id === 'principal') { const r = rumboDe(alzaBase()), d = distancia(sol.centro, muestras(sol), r); base.D_REF = d; return {t: sol.centro.clone(), p: sol.centro.clone().addScaledVector(r, d), min: d * .2, max: d * 1.7}; }
      if (id === 'todos') {
        const cs = [new THREE.Vector3(), ...hijos.ids().map(i => hijos.centro(i))], centro = new THREE.Box3().setFromPoints(cs).getCenter(new THREE.Vector3()), r = rumboDe(1);
        const pts = cs.flatMap(c => [[300, 0, 0], [-300, 0, 0], [0, 0, 300], [0, 0, -300]].map(l => c.clone().sub(centro).add(v.set(...l))));
        const d = distancia(centro, pts, r); return {t: centro, p: centro.clone().addScaledVector(r, d), min: d * .1, max: Math.min(26000, d * 1.5)};
      }
      const x = hijos.nodo(id); if (!x) return null;
      const r = rumboDe(alzaBase()), d = x.sol ? distancia(x.centro, muestras(x.sol), r) : 260;
      return {t: x.centro.clone(), p: x.centro.clone().addScaledVector(r, d), min: d * .2, max: d * 2};
    };
    const aplicar = q => { camara.position.copy(q.p); control.target.copy(q.t); control.minDistance = q.min; control.maxDistance = q.max; control.update(); quieta = true; };
    const volarA = q => {
      if (op.reducir || !corriendo) { vuelo = null; aplicar(q); return; }
      control.minDistance = 1; control.maxDistance = 1e5; // durante el vuelo el control no recorta la distancia
      vuelo = {k: 0, p0: camara.position.clone(), t0: control.target.clone(), q};
    };
    const volar = id => {
      const q = pose(id); if (!q) return false;
      modoVista = id === 'principal' || id === 'todos' ? id : 'hijo'; focoHijo = modoVista === 'hijo' ? id : null;
      caja.dataset.encuadre = modoVista; volarA(q); return true;
    };
    const ro = new ResizeObserver(() => { medir(); if (quieta && !vuelo) { const q = pose(focoHijo ?? modoVista); if (q) aplicar(q); } });
    ro.observe(caja); medir(); aplicar(pose('principal')); caja.dataset.encuadre = 'principal';

    /* ---------- toque: el orbe más cercano al dedo dentro de 28 px; doble toque en el vacío recentra ---------- */
    let abajo = null, ultimo = 0, tVer = 0;
    const alBajar = e => { abajo = abajo ? null : {x: e.clientX, y: e.clientY, t: e.timeStamp, boton: e.target.closest('button')}; }; // dos dedos = acercar, no tocar
    const enPantalla = o => { o.getWorldPosition(v); const lejos = camara.position.distanceTo(v); v.project(camara); return v.z > 1 ? null : {x: (v.x + 1) / 2 * caja.clientWidth, y: (1 - v.y) / 2 * caja.clientHeight, lejos}; };
    const alSubir = e => { if (abajo && Math.hypot(e.clientX - abajo.x, e.clientY - abajo.y) > 10) { abajo = null; quieta = false; } };
    // Se actúa en el clic, no al levantar el dedo: ese clic llega después y caería sobre el fondo de la hoja recién abierta, cerrándola.
    const alClic = e => {
      const d = abajo; abajo = null;
      if (!d || e.timeStamp - d.t > 500) return; // la hora del evento: un cuadro lento no descarta un toque bueno
      if (d.boton) { if (e.target !== d.boton && !d.boton.contains(e.target)) d.boton.click(); return; } // el control de cámara captura el dedo y la etiqueta se queda sin su clic
      const r = caja.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top;
      let mejor = null;
      const mirar = (o, hacer) => { const p = enPantalla(o); if (!p) return; const q = Math.hypot(p.x - x, p.y - y); if (q <= 28 && (!mejor || q < mejor.q)) mejor = {q, hacer}; };
      for (const o of sol.objetivos()) mirar(o, () => {
        const id = sol.idDe(o), b = nodos.get(id);
        if (op.etiquetas === 'tocar') { b.classList.add('ver'); clearTimeout(tVer); tVer = setTimeout(() => b.classList.remove('ver'), 3000); }
        else tocar(id);
      });
      for (const o of hijos.objetivos()) mirar(o, () => tocarSis(hijos.idDe(o)));
      for (const o of hijos.sondasEnOrbita()) mirar(o, () => tocarSis(o.userData.entrega, true)); // una Voyager: su entrega
      if (mejor) mejor.hacer();
      else if (performance.now() - ultimo < 350) volar(focoHijo ?? modoVista);
      ultimo = performance.now();
    };
    const alCancelar = () => { abajo = null; };
    caja.addEventListener('pointerdown', alBajar); caja.addEventListener('pointerup', alSubir); caja.addEventListener('click', alClic); caja.addEventListener('pointercancel', alCancelar);

    /* Etiquetas sin encimarse: por prioridad (Director, los que trabajan, los más cercanos), debajo o encima de su orbe; la que
       no cabe se oculta (el orbe sigue tocable). Con «Todos» solo queda la del Director. */
    const rotuloDe = o => o.children.find(x => x.isCSS2DObject);
    const colocarEtiquetas = () => {
      const W = caja.clientWidth, H = caja.clientHeight; if (!W || !H) return;
      const lista = [{b: sol.nucleo.label, l: sol.nucleo.mesh.parent.children.find(x => x.isCSS2DObject), dir: true, prio: 0}];
      for (const nd of sol.nodos.values()) {
        const e = estadoDe(nd.id); nd.mesh.getWorldPosition(v);
        lista.push({b: nd.label, l: rotuloDe(nd.mesh), y: nd.radio + 4, prio: (e === 'activo' || e === 'ayuda' || e === 'error' ? 1 : 3) + camara.position.distanceTo(v) / 5000 - (nd.label._visto ? .1 : 0)});
      }
      lista.sort((a, b) => a.prio - b.prio);
      const puestas = [], choca = (a, b) => a[0] < b[2] + 2 && a[2] > b[0] - 2 && a[1] < b[3] + 2 && a[3] > b[1] - 2;
      for (const it of lista) {
        const {b, l} = it; b._w ||= b.offsetWidth; b._h ||= b.offsetHeight;
        const esc = Number(b.style.scale) || 1, w = (b._w || 70) * esc, h = (b._h || 20) * esc; let ok = false;
        if (modoVista === 'principal' || (modoVista === 'todos' && it.dir)) for (const s of it.dir ? [1] : [-1, 1]) {
          if (!it.dir) { l.position.y = s * it.y; l.center.y = s < 0 ? 0 : 1; }
          v.copy(l.position); l.parent.localToWorld(v); v.project(camara); if (v.z > 1) continue;
          const x = (v.x + 1) / 2 * W, y = (1 - v.y) / 2 * H, alto = l.center.y ? y - h : y, cj = [x - w / 2, alto, x + w / 2, alto + h];
          if (cj[0] < 2 || cj[2] > W - 2 || cj[1] < 2 || cj[3] > H - 2 || puestas.some(q => choca(cj, q))) continue;
          puestas.push(cj); ok = true; break;
        }
        b._visto = ok; b.classList.toggle('oculto', !ok);
      }
    };

    /* ---------- cuadro ---------- */
    let antes = 0, cuadros = 0, ventana = 0, lentos = 0, n0 = 0;
    /** Dos ventanas seguidas bajo el 65 % de los fps pedidos: primero menos resolución, después menos adornos. */
    const vigilar = fps => {
      lentos = fps < Q.fps * .65 ? lentos + 1 : 0;
      if (lentos < 2) return;
      lentos = 0;
      if (pr > 1) { pr = Math.max(1, pr - .5); render.setPixelRatio(pr); medir(); }
      else if (calidad > 1) { calidad--; if (cielo && calidad < 3) cielo.visible = false; }
    };
    const paso = ms => {
      if (ms - antes < 1000 / Q.fps - 4) return;
      const dt = Math.min(.1, Math.max(0, (ms - antes) / 1000) || 0); antes = ms; M.t += dt; cuadros++; n0++;
      if (!ventana) ventana = ms;
      if (ms - ventana > 2000) { if (ms - ventana < 4000) vigilar(cuadros * 1000 / (ms - ventana)); cuadros = 0; ventana = ms; }
      const t = M.t, W = caja.clientWidth, H = caja.clientHeight, vel = op.reducir ? 0 : op.velocidad;
      let esperan = 0;
      for (const nd of sol.nodos.values()) { const e = estadoDe(nd.id); nd.apagado = e === 'apagado'; nd.estado = AL_PC[e]; if (e === 'esperando') esperan++; }
      sol.cuadro(t, dt, {vel, foco: null, cuota: () => 0, trabajo: () => 0, atenuado: () => 1, piensa: estadoDe(director) === 'activo', ancho: W, alto: H, detalle: true});
      hijos.cuadro(t, dt, {vel, ancho: W, alto: H});
      base.asteroides.fijar('principal', {centro: sol.centro, n: calidad >= 2 ? esperan : 0, color: 0xE59A38, radio: 260});
      base.asteroides.cuadro(t, dt); motas.cuadro(t, dt);
      if (vuelo) {
        vuelo.k = Math.min(1, vuelo.k + dt / 1.1); const k = vuelo.k < .5 ? 4 * vuelo.k ** 3 : 1 - (2 - 2 * vuelo.k) ** 3 / 2;
        camara.position.lerpVectors(vuelo.p0, vuelo.q.p, k); control.target.lerpVectors(vuelo.t0, vuelo.q.t, k);
        if (vuelo.k >= 1) { const q = vuelo.q; vuelo = null; aplicar(q); }
      }
      control.autoRotate = op.rotar && !op.reducir && !vuelo && modoVista !== 'todos' && ms > tocando;
      control.update();
      if (cielo) cielo.position.copy(camara.position);
      if (estrellas) estrellas.position.copy(modoVista === 'todos' || vuelo ? camara.position : control.target); // desde lejos envuelve a la cámara: visto desde fuera sería una nube
      if (n0 % 3 === 0) colocarEtiquetas();
      render.render(escena, camara); rotulos.render(escena, camara);
    };
    return {
      nodos,
      /** Para las pruebas: cuánto del ancho y del alto ocupan las órbitas proyectadas (0–1) con la cámara actual. */
      diag: () => { let mx = 0, my = 0; camara.updateMatrixWorld(true); for (const p of muestras(sol)) { w2.copy(p).add(sol.centro).project(camara); mx = Math.max(mx, Math.abs(w2.x)); my = Math.max(my, Math.abs(w2.y)); } return {ancho: mx, alto: my, calidad, pr, cielo: !!cielo?.visible, dibujos: render.info.render.calls, triangulos: render.info.render.triangles}; },
      activar: on => { corriendo = on; antes = performance.now(); ventana = cuadros = 0; render.setAnimationLoop(on ? paso : null); if (on) { medir(); if (quieta && !vuelo) { const q = pose(focoHijo ?? modoVista); if (q) aplicar(q); } } },
      hijos: lista => { ponerHijos(lista); if (focoHijo && !hijos.nodo(focoHijo)) volar('principal'); },
      /** `principal`, `todos` o el id de un sistema. Devuelve false si no hay a dónde volar (id desconocido). */
      volar,
      /** Para las pruebas: dónde está la cámara y qué mira. */
      camara: () => { const d = hijos.diagnostico(); return {p: camara.position.toArray(), t: control.target.toArray(), modo: modoVista, foco: focoHijo, hijos: d.sistemas, sondas: d.subs}; },
      pulso: (id, vuelta, falla) => { const nd = sol.nodos.get(id); if (nd && op.pulsos) { if (!vuelta) nd.vuelo++; else nd.vuelo = Math.max(0, nd.vuelo - 1); sol.pulso(id, nd.color, vuelta, '', falla); } },
      escribe: (id, archivo) => { sol.escribe(id); if (archivo && op.pulsos) sol.archivo(id, archivo); },
      oir: () => sol.oir(),
      evento: e => hijos.evento(e),
      quitar: () => {
        render.setAnimationLoop(null); ro.disconnect(); control.dispose(); clearTimeout(tVer); delete caja.dataset.encuadre;
        caja.removeEventListener('pointerdown', alBajar); caja.removeEventListener('pointerup', alSubir); caja.removeEventListener('click', alClic); caja.removeEventListener('pointercancel', alCancelar);
        escena.traverse(o => { o.geometry?.dispose(); for (const m of [o.material].flat()) { m?.map?.dispose(); m?.dispose(); } });
        glow.dispose(); aroTex.dispose(); render.dispose(); render.forceContextLoss(); render.domElement.remove(); rotulos.domElement.remove();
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
    pulso(id, vuelta, falla = false) { (tres ?? plano)?.pulso(id, vuelta, falla); },
    /** Llegó texto o una herramienta de `id`; con `archivo`, además se ve su nombre un instante. */
    escribe(id, archivo) { tres?.escribe(id, archivo); },
    /** Mandaste un mensaje: sale una onda del Director. */
    oir() { tres?.oir(); },
    /** `sistema_ev`: lo que pasa dentro de un sistema hijo. */
    evento(e) { tres?.evento(e); },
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
