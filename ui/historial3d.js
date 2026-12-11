/* Constelación de Historial (v19): un lóbulo por proyecto con sus conversaciones (lo reciente en la corteza, lo antiguo hacia
   dentro) y los hechos que el Director recordó. Hilos cronológicos, arcos entre conversaciones que tocaron los mismos archivos
   y puente a la constelación de Archivos. Mismo lenguaje visual que `constelacion3d.js`. */
import {PALETA, mezcla, materialEstrellas, calidadDe, crearGiro, cajasDePaneles, plegable, etiquetasSinChoque, masCercanos} from '/constelacion3d.js';
import {crearImpulsos} from '/impulsos3d.js';

export const ORIGEN = [960, 1450, -100];
const N_ETIQUETAS = 24, RADIO_PICK = 14;
/** v29: el historial guarda hasta MAX_CONV conversaciones; las más antiguas se las come el agujero negro del centro. */
export const MAX_CONV = 50;
const T_COMER = 2.2, T_VIAJE = 1.3;

/** Corrimiento al rojo: 0 = la más reciente (azul) → 1 = la más antigua (roja), pasando por un blanco cálido. */
export function corrimiento(THREE, e) {
  const azul = new THREE.Color('#5E9BFF'), blanco = new THREE.Color('#EDE6D6'), rojo = new THREE.Color('#E0473A');
  return e < .5 ? azul.lerp(blanco, e * 2) : blanco.lerp(rojo, (e - .5) * 2);
}

/** Agujero negro tipo Gargantúa: horizonte negro, disco de acreción con Doppler y el anillo de fotones doblado por la lente. */
function crearAgujero(THREE) {
  const g = new THREE.Group(), uni = {uT: {value: 0}, uHambre: {value: 0}};
  const ruido = `float h(vec2 p){return fract(sin(dot(p,vec2(12.9898,78.233)))*43758.5453);}
    float ruido(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+vec2(1,1)),f.x),f.y);}`;
  const vert = 'varying vec2 vP; void main(){ vP = position.xy; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }';
  const mat = frag => new THREE.ShaderMaterial({uniforms: uni, vertexShader: vert, fragmentShader: frag, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending, side: THREE.DoubleSide});
  const horizonte = new THREE.Mesh(new THREE.SphereGeometry(1, 48, 24), new THREE.MeshBasicMaterial({color: 0x000000}));
  const disco = new THREE.Mesh(new THREE.RingGeometry(1.5, 6.5, 192, 1), mat(`uniform float uT, uHambre; varying vec2 vP; ${ruido}
    void main(){
      float r = length(vP), a = atan(vP.y, vP.x), x = (r - 1.5) / 5.;
      float giro = a + uT * 1.4 / r;                                   // lo de adentro gira más rápido
      float b = ruido(vec2(giro * 5., r * 2.)) * .55 + ruido(vec2(giro * 15., r * 7.)) * .45;
      float I = pow(1. - x, 2.4) * smoothstep(0., .05, x) * (.4 + .8 * b) * (1. + .6 * cos(a)) * (1. + uHambre);
      gl_FragColor = vec4(mix(vec3(1., .94, .82), vec3(1., .5, .15), x) * I, I);
    }`));
  disco.rotation.x = -Math.PI / 2 + .2;
  // Siempre de cara a la cámara: el anillo de fotones fino y el disco de detrás, arqueado por encima del horizonte.
  const lente = new THREE.Mesh(new THREE.RingGeometry(1.01, 2.8, 192, 1), mat(`uniform float uT, uHambre; varying vec2 vP; ${ruido}
    void main(){
      float r = length(vP), a = atan(vP.y, vP.x);
      float fotones = exp(-pow((r - 1.07) / .045, 2.)) * 1.3;
      float arco = pow(max(0., 1. - (r - 1.1) / 1.7), 3.) * smoothstep(-.2, .9, vP.y / r) * (.5 + .5 * ruido(vec2(a * 8. + uT * .5, r * 4.)));
      float I = (fotones + arco * .55) * (1. + uHambre * .7);
      gl_FragColor = vec4(vec3(1., .86, .62) * I, I);
    }`));
  g.add(horizonte, disco, lente);
  let destello = -10;
  return {
    grupo: g,
    destello(t) { destello = t; },
    cuadro(t, camera, hambre) {
      uni.uT.value = t;
      uni.uHambre.value += ((hambre ? .8 : 0) + Math.max(0, 1 - (t - destello) / .6) * 1.6 - uni.uHambre.value) * .15;
      lente.quaternion.copy(camera.quaternion);
    },
  };
}
const TIPO = {hub: 0, conv: 1, hecho: 2};
const AMBAR = '#E59A38', CIAN = '#4CC9B0', BERMELLON = '#D9534F';
const fecha = ms => new Date(ms).toLocaleDateString('es-CL', {day: '2-digit', month: '2-digit', year: 'numeric'});
const recorte = (t, n) => t.length > n ? t.slice(0, n - 1) + '…' : t;

export function crearHistorial(ctx) {
  const {THREE, CSS2DObject, scene, camera, renderer, controls, M, h, contenedor} = ctx;
  const grupo = new THREE.Group(); grupo.position.set(...ORIGEN); grupo.visible = false; scene.add(grupo);
  const centro = new THREE.Vector3(...ORIGEN), medio = new THREE.Vector3();
  const estado = {datos: null, texto: '', sel: -1, sobre: -1, busqueda: '', aciertos: [], acierto: -1, cargando: false, pickMs: 0};
  let N = 0, pos, nodos = [], estrellas = null, hubs = null, capas = {}, colores = [], idx, reloj = 0, vuelo = null, tEtq = 0, tPulso = 0, encuadrado = false, radio = 230, pide = null;

  const agujero = crearAgujero(THREE); grupo.add(agujero.grupo);
  const comidas = new Map(); // id de conversación → {t0, desde: [x, y, z]}: va cayendo en espiral al agujero
  let arrastre = null, viaje = null, hambre = false, edades = new Map(), avisoHasta = 0;
  let cal = calidadDe(ctx.prefs?.().calidad), destellos = false;
  const giro = crearGiro({THREE, camera, controls, centro: () => centro.clone().add(medio)});
  const tramosArco = () => Math.round(cal.arcos * 2 / 3);
  /** Punto de control de un arco entre archivos comunes (el mismo al dibujarlo y al recorrerlo). */
  const control = (A, B, alza) => [(A[0] + B[0]) / 2 * 1.12, (A[1] + B[1]) / 2 + alza, (A[2] + B[2]) / 2 * 1.12];
  const impulsos = crearImpulsos({
    THREE, grupo, material: () => materialEstrellas(THREE, renderer.getPixelRatio(), reloj, cal.halo),
    alLlegar(nodo, fuerza) {
      const k = idx?.[nodo], a = estrellas?.geometry.attributes.aPulso;
      if (k >= 0 && a && reloj - 1.5 + .3 * fuerza > a.array[k]) { a.array[k] = reloj - 1.5 + .3 * fuerza; destellos = true; }
    },
  });
  impulsos.tamano(cal.impulsos);

  const btn = (texto, titulo, f, clase = '') => h('button', {type: 'button', class: ('c-btn ' + clase).trim(), title: titulo, text: texto, onclick: f});
  const campo = h('input', {type: 'search', class: 'c-buscar', placeholder: 'Buscar conversaciones (Ctrl+F)', 'aria-label': 'Buscar en el historial'});
  const cuenta = h('span', {class: 'c-cuenta', 'aria-live': 'polite'});
  const info = h('div', {class: 'c-info', role: 'status', 'aria-live': 'polite'});
  const hud = h('div', {class: 'c-hud', hidden: '', role: 'region', 'aria-label': 'Controles del historial'},
    h('div', {class: 'c-fila'}, campo, cuenta, btn('◀', 'Coincidencia anterior', () => saltar(-1), 'c-mini'), btn('▶', 'Coincidencia siguiente', () => saltar(1), 'c-mini')),
    h('div', {class: 'c-fila'}, btn('Encuadrar', 'Ver todo el historial', () => { soltar(); encuadrar(); }), btn('Refrescar', 'Volver a leer el historial', () => cargar())),
    info);
  const ficha = h('aside', {class: 'c-ficha', hidden: '', 'aria-label': 'Ficha de la conversación'});
  contenedor.append(hud, ficha);
  plegable(h, hud);
  campo.addEventListener('input', () => buscar(campo.value));
  campo.addEventListener('keydown', e => {
    if (e.key === 'Enter') { e.preventDefault(); saltar(e.shiftKey ? -1 : estado.acierto < 0 ? 0 : 1); }
    else if (e.key === 'Escape') { e.stopPropagation(); if (campo.value) { campo.value = ''; buscar(''); } else campo.blur(); }
  });
  const etiquetas = Array.from({length: N_ETIQUETAS}, () => { const el = h('div', {class: 'c-etq'}), o = new CSS2DObject(el); o.visible = false; o.center.set(.5, 1.35); grupo.add(o); return {el, o}; });

  /* ---------- datos y construcción ---------- */
  async function cargar() {
    if (estado.cargando) return;
    estado.cargando = true; if (performance.now() > avisoHasta) info.textContent = estado.datos ? 'Actualizando…' : 'Cargando…';
    try {
      const r = await fetch('/api/constelacion/historial');
      if (!r.ok) throw new Error(await r.text());
      const texto = await r.text();
      if (texto !== estado.texto) { estado.texto = texto; construir(JSON.parse(texto)); }
      const d = estado.datos;
      if (performance.now() > avisoHasta) info.textContent = d.conversaciones.length || d.hechos.length ? `${d.conversaciones.length} conversaciones · ${d.hechos.length} hechos · ${d.proyectos.length} proyectos` : 'Todavía no hay historial.';
    } catch (e) { info.textContent = `No se pudo cargar: ${String(e.message ?? e).slice(0, 80)}`; }
    finally { estado.cargando = false; }
  }
  const liberar = () => { for (const o of [estrellas, hubs, ...Object.values(capas)]) { if (!o) continue; grupo.remove(o); o.geometry.dispose(); o.material.dispose(); o.dispose?.(); } estrellas = hubs = null; capas = {}; impulsos.fijar([]); };
  const punto = i => [pos[3 * i], pos[3 * i + 1], pos[3 * i + 2]];
  function lineas(nombre, pares, opacidad, color, curva = 0) {
    const p = [], c = [];
    for (const [a, b, n] of pares) {
      const A = punto(a), B = punto(b), col = color(a, b, n), tramos = curva ? tramosArco() : 1;
      const m = control(A, B, curva);
      const en = t => curva ? [0, 1, 2].map(k => (1 - t) ** 2 * A[k] + 2 * (1 - t) * t * m[k] + t * t * B[k]) : t ? B : A;
      for (let i = 0; i < tramos; i++) { p.push(...en(i / tramos), ...en((i + 1) / tramos)); for (let v = 0; v < 2; v++) c.push(col.r, col.g, col.b); }
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.BufferAttribute(new Float32Array(p), 3)); g.setAttribute('color', new THREE.BufferAttribute(new Float32Array(c), 3));
    const o = new THREE.LineSegments(g, new THREE.LineBasicMaterial({vertexColors: true, opacity: opacidad, ...mezcla(THREE)}));
    o.frustumCulled = false; capas[nombre] = o; grupo.add(o);
    return o;
  }
  function construir(d) {
    // Lo elegido (conversación o hecho) sigue elegido aunque se redibuje.
    const clave = (n, x) => n?.[3] === TIPO.conv ? 'c' + x.conversaciones[n[5]].id : n?.[3] === TIPO.hecho ? 'h' + x.hechos[n[5]].fecha + x.hechos[n[5]].t : null;
    const antes = estado.sel >= 0 && estado.datos ? clave(nodos[estado.sel], estado.datos) : null;
    liberar();
    if (!N) encuadrado = false; // lo anterior estaba vacío: hay que encuadrar de nuevo
    estado.datos = d; nodos = d.nodos; N = nodos.length;
    pos = new Float32Array(N * 3);
    const caja = new THREE.Box3(), v = new THREE.Vector3();
    nodos.forEach((n, i) => { pos.set(n.slice(0, 3), 3 * i); caja.expandByPoint(v.set(n[0], n[1], n[2])); });
    // Se encuadra la nube real (con pocos proyectos no está centrada en el cerebro).
    if (N) caja.getCenter(medio); else medio.set(0, 0, 0);
    radio = 70; for (let i = 0; i < N; i++) radio = Math.max(radio, Math.hypot(pos[3 * i] - medio.x, pos[3 * i + 1] - medio.y, pos[3 * i + 2] - medio.z));
    // Edad: 0 la más reciente, 1 la más antigua. Lo viejo gira y cae hacia el agujero del centro.
    const orden = d.conversaciones.map((c, k) => k).sort((a, b) => d.conversaciones[b].actualizada - d.conversaciones[a].actualizada);
    // Cada conversación ocupa su lugar fijo en una espiral de MAX_CONV lugares (la más nueva afuera): con pocas, la espiral no se deforma.
    edades = new Map(orden.map((k, r) => [k, Math.min(1, r / (MAX_CONV - 1))]));
    const VUELTAS = 2, R0 = Math.max(radio, 60 + MAX_CONV * 3.2);
    // e^.7: los lugares de afuera (los recientes) quedan más separados; con pocas conversaciones no se amontonan en un arco.
    const lugar = e => { const q = -(e ** .7) * VUELTAS * 6.2832, r = R0 * (1 - .8 * e ** .9); return [medio.x + Math.cos(q) * r, medio.y + Math.sin(e * 19) * R0 * .03, medio.z + Math.sin(q) * r]; };
    const viejo = pos.slice();
    nodos.forEach((nd, i) => { if (nd[3] === TIPO.conv) pos.set(lugar(edades.get(nd[5])), 3 * i); });
    // Los hechos viajan con su conversación (a no más de 24 de ella): antes quedaban donde los puso el servidor y sus anclas cruzaban el mapa.
    for (const [hh, cc] of d.anclas) {
      if (nodos[hh][3] !== TIPO.hecho || nodos[cc][3] !== TIPO.conv) continue;
      const dx = viejo[3 * hh] - viejo[3 * cc], dy = viejo[3 * hh + 1] - viejo[3 * cc + 1], dz = viejo[3 * hh + 2] - viejo[3 * cc + 2], l = Math.hypot(dx, dy, dz), k = l > 24 ? 24 / l : 1;
      pos.set([pos[3 * cc] + dx * k, pos[3 * cc + 1] + dy * k, pos[3 * cc + 2] + dz * k], 3 * hh);
    }
    // Cada proyecto, dentro de la espiral y mirando hacia sus conversaciones: sus hilos salen como rayos, no se cruzan.
    nodos.forEach((nd, i) => {
      if (nd[3] !== TIPO.hub) return;
      let sx = 0, sz = 0;
      nodos.forEach((c, j) => { if (c[3] === TIPO.conv && c[4] === nd[4]) { sx += pos[3 * j] - medio.x; sz += pos[3 * j + 2] - medio.z; } });
      if (sx || sz) { const a = Math.atan2(sz, sx); pos.set([medio.x + Math.cos(a) * R0 * .42, medio.y, medio.z + Math.sin(a) * R0 * .42], 3 * i); }
    });
    radio = Math.max(radio, R0);
    // Lugares libres: estrellas apagadas (sin clic) y el rastro tenue de la espiral.
    const libres = Array.from({length: Math.max(0, MAX_CONV - orden.length)}, (_, j) => lugar((orden.length + j) / (MAX_CONV - 1)));
    const lleno = Math.min(1, orden.length / MAX_CONV);
    const rastro = Array.from({length: 241}, (_, j) => lugar(j / 240));
    agujero.grupo.position.copy(medio); agujero.grupo.scale.setScalar(Math.max(9, radio * .04)); // el disco llega a ~0,26 del radio: la última vuelta roza el borde
    // Más de MAX_CONV: las más antiguas (y no abiertas en una pestaña) van al agujero.
    orden.slice(MAX_CONV).map(k => d.conversaciones[k]).filter(c => !c.abierta).forEach((c, j) => { if (!comidas.has(c.id)) comidas.set(c.id, {t0: null, espera: j * .45}); });
    colores = d.proyectos.map(p => new THREE.Color(PALETA[p.hue % PALETA.length]));
    const marcas = nodos.map((_, i) => i).filter(i => nodos[i][3] !== TIPO.hub);
    idx = new Int32Array(N).fill(-1);
    const n = marcas.length, p = new Float32Array(n * 3), c = new Float32Array(n * 3), tam = new Float32Array(n), al = new Float32Array(n), pul = new Float32Array(n).fill(-100), rgb = {};
    const ambar = new THREE.Color(AMBAR);
    marcas.forEach((i, k) => {
      idx[i] = k; p.set(punto(i), 3 * k);
      const conv = nodos[i][3] === TIPO.conv ? d.conversaciones[nodos[i][5]] : null;
      const col = !conv ? ambar : corrimiento(THREE, edades.get(nodos[i][5]) ?? 0);
      col.getRGB(rgb, THREE.SRGBColorSpace); c.set([rgb.r, rgb.g, rgb.b], 3 * k);
      tam[k] = conv ? 17 + Math.min(14, Math.log2(1 + conv.mensajes) * 2.4) : 10;
      al[k] = conv ? .55 + .4 * lleno : .7; // cuanto más lleno el historial, más brillan las guardadas
    });
    const g = new THREE.BufferGeometry();
    for (const [nombre, datos, m] of [['position', p, 3], ['aColor', c, 3], ['aSize', tam, 1], ['aAlpha', al, 1], ['aPulso', pul, 1]]) g.setAttribute(nombre, new THREE.BufferAttribute(datos, m));
    estrellas = new THREE.Points(g, materialEstrellas(THREE, renderer.getPixelRatio(), reloj, cal.halo)); estrellas.frustumCulled = false; grupo.add(estrellas);
    // Las apagadas comparten material (mismo tiempo y halo); no están en `nodos`, así que no se pueden elegir ni arrastrar.
    const gv = new THREE.BufferGeometry(), nl = libres.length;
    gv.setAttribute('position', new THREE.BufferAttribute(new Float32Array(libres.flat()), 3));
    gv.setAttribute('aColor', new THREE.BufferAttribute(new Float32Array(nl * 3).fill(.62), 3));
    gv.setAttribute('aSize', new THREE.BufferAttribute(new Float32Array(nl).fill(9), 1));
    gv.setAttribute('aAlpha', new THREE.BufferAttribute(new Float32Array(nl).fill(.16), 1));
    gv.setAttribute('aPulso', new THREE.BufferAttribute(new Float32Array(nl).fill(-100), 1));
    capas.libres = new THREE.Points(gv, estrellas.material); capas.libres.frustumCulled = false; capas.libres.visible = nl > 0; grupo.add(capas.libres);
    const gr = new THREE.BufferGeometry().setFromPoints(rastro.map(q => new THREE.Vector3(...q)));
    capas.rastro = new THREE.Line(gr, new THREE.LineBasicMaterial({color: 0x9AA3A6, transparent: true, opacity: .07, depthWrite: false})); capas.rastro.frustumCulled = false; grupo.add(capas.rastro);
    estrellas.userData = {tam: tam.slice(), al: al.slice(), marcas};
    const deHub = nodos.map((_, i) => i).filter(i => nodos[i][3] === TIPO.hub);
    hubs = new THREE.InstancedMesh(new THREE.IcosahedronGeometry(1, 1), new THREE.MeshBasicMaterial({transparent: true, opacity: .55}), Math.max(1, deHub.length));
    const mat = new THREE.Matrix4();
    deHub.forEach((i, k) => { mat.makeScale(4.4, 4.4, 4.4).setPosition(...punto(i)); hubs.setMatrixAt(k, mat); hubs.setColorAt(k, colores[nodos[i][4]]); });
    hubs.count = deHub.length; hubs.frustumCulled = false; grupo.add(hubs);
    lineas('hilos', d.hilos, .3, a => colores[nodos[a][4]]);
    lineas('anclas', d.anclas, .22, () => ambar);
    const cian = new THREE.Color(CIAN), tenue = new THREE.Color();
    lineas('compartidos', d.compartidos, .6, (_, __, k) => tenue.copy(cian).multiplyScalar(Math.min(1, .35 + k * .12)).clone(), 36);
    lineas('foco', [], .95, () => ambar);
    // Chispas por el hilo cronológico y por los arcos de archivos comunes.
    const arista = (a, b, alza) => { const A = punto(a), B = punto(b); return {a, b, A, B, M: alza ? control(A, B, alza) : null, color: colores[nodos[a][4]]}; };
    impulsos.fijar([...d.hilos.map(([a, b]) => arista(a, b, 0)), ...d.compartidos.map(([a, b]) => arista(a, b, 36))]);
    estado.sel = antes ? nodos.findIndex(n => clave(n, d) === antes) : -1;
    if (estado.busqueda) buscar(estado.busqueda); else pintar();
    mostrarFicha();
    if (N) { vistaTotal(); if (!encuadrado && grupo.visible && M.sector === 'historial') { encuadrado = true; encuadrar(); } }
  }

  const nodoDeConversacion = id => { const k = estado.datos?.conversaciones.findIndex(c => c.id === id) ?? -1; return k < 0 ? -1 : nodos.findIndex(n => n[3] === TIPO.conv && n[5] === k); };
  /** Nodos unidos a `i` por un hilo, un ancla o archivos en común. */
  function vecinos(i) {
    const d = estado.datos, s = new Set();
    for (const [a, b] of [...d.hilos, ...d.anclas, ...d.compartidos]) { if (a === i) s.add(b); if (b === i) s.add(a); }
    return s;
  }
  function pintar() {
    if (!estrellas) return;
    const {tam, al, marcas} = estrellas.userData, A = estrellas.geometry.attributes.aAlpha, T = estrellas.geometry.attributes.aSize;
    const ac = estado.busqueda ? new Set(estado.aciertos) : null, v = !ac && estado.sel >= 0 ? vecinos(estado.sel) : null;
    marcas.forEach((i, k) => {
      const f = ac ? (ac.has(i) ? 1 : .1) : v ? (i === estado.sel || v.has(i) ? 1 : .18) : 1;
      A.array[k] = al[k] * f; T.array[k] = tam[k] * (i === estado.sel ? 1.6 : 1);
    });
    A.needsUpdate = T.needsUpdate = true;
    for (const [nombre, base] of [['hilos', .3], ['anclas', .22], ['compartidos', .6]]) capas[nombre].material.opacity = base * (ac || v ? .25 : 1);
    pintarFoco();
  }
  function pintarFoco() {
    if (!capas.foco) return;
    const i = estado.sobre >= 0 ? estado.sobre : estado.sel, p = [], c = [], col = new THREE.Color(AMBAR), cian = new THREE.Color(CIAN);
    if (i >= 0) for (const [lista, color] of [[estado.datos.hilos, col], [estado.datos.anclas, col], [estado.datos.compartidos, cian]]) for (const [a, b] of lista) {
      if (a !== i && b !== i) continue;
      p.push(...punto(a), ...punto(b)); for (let k = 0; k < 2; k++) c.push(color.r, color.g, color.b);
    }
    capas.foco.geometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array(p), 3));
    capas.foco.geometry.setAttribute('color', new THREE.BufferAttribute(new Float32Array(c), 3));
    capas.foco.visible = p.length > 0;
  }

  /* ---------- cámara, selección y ficha ---------- */
  const mundo = i => new THREE.Vector3(...punto(i)).add(centro);
  function mover(posicion, mira, dur) {
    if (ctx.reducir()) { camera.position.copy(posicion); controls.target.copy(mira); vuelo = null; return; }
    vuelo = {t0: reloj, dur, desde: {pos: camera.position.clone(), tgt: controls.target.clone()}, hasta: {pos: posicion, tgt: mira}};
  }
  const volar = (destino, dist) => mover(destino.clone().addScaledVector(destino.clone().sub(centro).normalize().add(new THREE.Vector3(0, .12, .3)).normalize(), dist), destino.clone(), .7);
  const vistaTotal = () => {
    const d = Math.min(2000, radio * 1.12 / Math.sin(Math.atan(Math.tan(camera.fov * Math.PI / 360) * Math.min(1, camera.aspect || 1))));
    const m = centro.clone().add(medio);
    Object.assign(M.SECTORES.historial, {pos: [m.x, m.y + d * .56, m.z + d * .83], tgt: [m.x, m.y, m.z]});
    return new THREE.Vector3(...M.SECTORES.historial.pos);
  };
  const encuadrar = () => { const p = vistaTotal(); mover(p, centro.clone().add(medio), .8); };
  function seleccionar(i, {volarA = true} = {}) {
    if (i < 0 || i >= N) return;
    estado.sel = i; estado.sobre = -1;
    if (estado.busqueda) { estado.busqueda = ''; estado.aciertos = []; campo.value = ''; cuenta.textContent = ''; }
    pintar(); mostrarFicha();
    if (volarA) volar(mundo(i), nodos[i][3] === TIPO.hub ? 260 : 170);
  }
  /** Clic en una conversación: la cámara viaja hasta su estrella, que crece, y al llegar se abre su chat (y su director). */
  function viajarA(i) {
    const c = convDe(i);
    if (ctx.reducir()) { Promise.resolve(ctx.abrirConversacion(c.id)).then(() => M.verSistema?.('principal')); return; }
    seleccionar(i, {volarA: false});
    const destino = mundo(i);
    mover(destino.clone().addScaledVector(camera.position.clone().sub(destino).normalize(), 34), destino, T_VIAJE);
    viaje = {i, id: c.id, t0: reloj};
  }
  /** Al agujero: cae en espiral y, al cruzar el horizonte, se borra (se puede deshacer hasta cerrar Lince). */
  function comer(id, desde) { comidas.set(id, {t0: reloj, desde, espera: 0}); }
  async function devorar(id, titulo) {
    const r = await fetch(`/api/historial/${encodeURIComponent(id)}`, {method: 'DELETE'}).catch(() => null);
    if (!r?.ok) { comidas.delete(id); info.textContent = `No se pudo borrar «${recorte(titulo || '(sin título)', 30)}».`; cargar(); return; }
    const deshacer = btn('Deshacer', 'Sacarla del agujero', async () => {
      await fetch(`/api/historial/${encodeURIComponent(id)}/recuperar`, {method: 'POST'}); comidas.delete(id); avisoHasta = 0; ctx.alCambiarHistorial?.(); cargar();
    }, 'c-mini');
    info.replaceChildren(`«${recorte(titulo || '(sin título)', 30)}» cayó al agujero negro. `, deshacer); avisoHasta = performance.now() + 10000;
    ctx.alCambiarHistorial?.();
    if (![...comidas.values()].some(c => !c.hecha)) setTimeout(cargar, 400); // el resto de la cola termina antes de redibujar
  }
  function soltar() {
    if (estado.sel < 0) return false;
    estado.sel = -1; pintar(); mostrarFicha();
    if (grupo.visible) encuadrar();
    return true;
  }
  function mostrarFicha() {
    const i = estado.sel, d = estado.datos;
    ficha.hidden = i < 0 || !d || M.sector !== 'historial'; // solo en su sector
    if (ficha.hidden) { ficha.replaceChildren(); return; }
    const [, , , tipo, p, k] = nodos[i], proy = d.proyectos[p];
    const cerrar = btn('×', 'Soltar (Esc)', soltar, 'c-mini c-x'); cerrar.setAttribute('aria-label', 'Soltar la selección');
    const marca = h('i', {class: 'c-pt', 'aria-hidden': 'true'}); marca.style.background = tipo === TIPO.hecho ? AMBAR : PALETA[proy.hue % PALETA.length];
    const cab = titulo => h('header', {}, marca, h('h3', {text: titulo}), cerrar);
    // La misma acción que el doble clic del panel Historial (si ya está en una pestaña, la enfoca).
    const abrir = c => btn(c.abierta ? 'Ir a su pestaña' : 'Abrir conversación', 'Abrirla en Lince', async () => { await ctx.abrirConversacion(c.id); await cargar(); }, 'c-pri');
    const convsDe = lista => h('ul', {class: 'c-vecinos'}, ...lista.map(j => { const c = d.conversaciones[nodos[j][5]]; return h('li', {}, h('button', {type: 'button', onclick: () => seleccionar(j)}, h('span', {text: c.t || '(sin título)'}), h('small', {text: fecha(c.actualizada)}))); }));
    if (tipo === TIPO.hub) {
      const lista = nodos.map((_, j) => j).filter(j => nodos[j][3] === TIPO.conv && nodos[j][4] === p).sort((a, b) => d.conversaciones[nodos[b][5]].actualizada - d.conversaciones[nodos[a][5]].actualizada);
      ficha.replaceChildren(cab(proy.n), h('p', {class: 'c-meta', text: `${proy.c} conversaciones · ${proy.h} hechos`}), ...(proy.carpeta ? [h('p', {class: 'c-ruta', text: proy.carpeta})] : []), convsDe(lista.slice(0, 40)));
      return;
    }
    if (tipo === TIPO.hecho) {
      const hecho = d.hechos[k], ancla = d.anclas.find(([a]) => a === i)?.[1];
      const origen = ancla !== undefined && nodos[ancla][3] === TIPO.conv ? d.conversaciones[nodos[ancla][5]] : null;
      ficha.replaceChildren(cab('Hecho recordado'), h('p', {class: 'c-meta', text: `${proy.n} · ${hecho.fecha}`}), h('p', {class: 'c-hecho', text: hecho.t}),
        ...(origen ? [h('div', {class: 'c-acciones'}, abrir(origen)), h('h4', {text: 'Su conversación'}), convsDe([ancla])]
          : [h('p', {class: 'c-meta', text: 'No se sabe en qué conversación se anotó.'})]));
      return;
    }
    const suyos = d.anclas.filter(([, b]) => b === i).map(([a]) => a);
    const c = d.conversaciones[k], parientes = d.compartidos.filter(([a, b]) => a === i || b === i).sort((x, y) => y[2] - x[2]).map(([a, b]) => a === i ? b : a);
    ficha.replaceChildren(
      cab(c.t || '(sin título)'),
      h('p', {class: 'c-meta', text: `${proy.n} · ${fecha(c.creada)}${fecha(c.actualizada) !== fecha(c.creada) ? ' → ' + fecha(c.actualizada) : ''} · ${c.mensajes} mensajes${c.abierta ? ' · abierta en una pestaña' : ' · cerrada'}${c.estado === 'interrumpida' ? ' · interrumpida' : ''}`}),
      h('div', {class: 'c-acciones'},
        abrir(c),
        btn('Exportar a .md', 'Descargar la conversación', () => ctx.exportar({id: c.id, titulo: c.t})),
        ...(c.archivos.length ? [btn('Ver sus archivos en 3D', 'Ir a la constelación de Archivos y encenderlos', () => ctx.verArchivos(c.archivos, c.t))] : [])),
      ...(c.archivos.length ? [h('h4', {text: `Archivos tocados (${c.archivos.length})`}), h('ul', {class: 'c-vecinos'}, ...c.archivos.map(a => h('li', {}, h('button', {type: 'button', title: a, onclick: () => ctx.verArchivos([a], c.t, true)}, h('span', {text: a.split('\\').pop()}), h('small', {text: a.split('\\').slice(-2, -1)[0] ?? ''})))))] : []),
      ...(suyos.length ? [h('h4', {text: `Recordado aquí (${suyos.length})`}), h('ul', {class: 'c-vecinos'}, ...suyos.map(a => { const x = d.hechos[nodos[a][5]]; return h('li', {}, h('button', {type: 'button', title: x.t, onclick: () => seleccionar(a)}, h('span', {text: x.t}), h('small', {text: x.fecha}))); }))] : []),
      ...(parientes.length ? [h('h4', {text: 'Tocaron lo mismo'}), convsDe(parientes)] : []));
  }

  /* ---------- búsqueda ---------- */
  function buscar(q) {
    estado.busqueda = q.trim().toLowerCase(); estado.aciertos = []; estado.acierto = -1;
    const d = estado.datos;
    if (d && estado.busqueda) {
      const t = estado.busqueda;
      nodos.forEach((n, i) => {
        if (n[3] === TIPO.conv) { const c = d.conversaciones[n[5]]; if (c.t.toLowerCase().includes(t) || c.archivos.some(a => a.toLowerCase().includes(t))) estado.aciertos.push(i); }
        else if (n[3] === TIPO.hecho && d.hechos[n[5]].t.toLowerCase().includes(t)) estado.aciertos.push(i);
      });
    }
    cuenta.textContent = estado.busqueda ? `${estado.aciertos.length}` : '';
    if (estado.sel >= 0) { estado.sel = -1; mostrarFicha(); }
    pintar();
  }
  function saltar(paso) {
    const n = estado.aciertos.length; if (!n) return;
    estado.acierto = estado.acierto < 0 ? 0 : (estado.acierto + paso + n) % n;
    const i = estado.aciertos[estado.acierto];
    cuenta.textContent = `${estado.acierto + 1}/${n}`;
    estado.sel = i; pintar(); mostrarFicha(); volar(mundo(i), 170);
  }

  /* ---------- picking y etiquetas ---------- */
  const mat4 = new THREE.Matrix4(), trasl = new THREE.Matrix4().makeTranslation(...ORIGEN);
  const proyectar = () => {
    camera.updateMatrixWorld();
    const e = mat4.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse).multiply(trasl).elements, W = renderer.domElement.clientWidth, H = renderer.domElement.clientHeight;
    return i => {
      const x = pos[3 * i], y = pos[3 * i + 1], z = pos[3 * i + 2], w = e[3] * x + e[7] * y + e[11] * z + e[15];
      return w <= 0 ? null : {x: ((e[0] * x + e[4] * y + e[8] * z + e[12]) / w * .5 + .5) * W, y: (.5 - (e[1] * x + e[5] * y + e[9] * z + e[13]) / w * .5) * H, w};
    };
  };
  function picar(x, y) {
    if (!estrellas) return -1;
    const t0 = performance.now(), p = proyectar();
    let mejor = -1, punt = Infinity;
    for (let i = 0; i < N; i++) {
      const s = p(i); if (!s) continue;
      const d = Math.hypot(s.x - x, s.y - y);
      if (d <= RADIO_PICK && d + s.w * .004 < punt) { punt = d + s.w * .004; mejor = i; }
    }
    estado.pickMs = performance.now() - t0;
    return mejor;
  }
  function enPantalla(i) { const s = proyectar()(i), r = renderer.domElement.getBoundingClientRect(); return s && {x: r.left + s.x, y: r.top + s.y}; }
  const activo = () => grupo.visible && M.sector === 'historial' && !M.vuelo;
  const local = ev => { const r = renderer.domElement.getBoundingClientRect(); return [ev.clientX - r.left, ev.clientY - r.top]; };
  let abajo = null;
  const esConv = i => i >= 0 && nodos[i][3] === TIPO.conv;
  const convDe = i => estado.datos.conversaciones[nodos[i][5]];
  /** Centro del agujero en pantalla y su radio aparente (para soltar encima). */
  function agujeroEnPantalla() {
    const r = renderer.domElement, v = agujero.grupo.getWorldPosition(new THREE.Vector3()), b = v.clone().add(new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 0).multiplyScalar(agujero.grupo.scale.x * 3));
    const a = v.project(camera), c = b.project(camera), aPx = (p => ({x: (p.x * .5 + .5) * r.clientWidth, y: (.5 - p.y * .5) * r.clientHeight}));
    const A = aPx(a), C = aPx(c);
    return {x: A.x, y: A.y, r: Math.max(36, Math.hypot(C.x - A.x, C.y - A.y)), delante: a.z < 1};
  }
  const sobreAgujero = (x, y) => { const s = agujeroEnPantalla(); return s.delante && Math.hypot(x - s.x, y - s.y) <= s.r; };
  renderer.domElement.addEventListener('pointerdown', e => {
    abajo = {x: e.clientX, y: e.clientY, t: performance.now()};
    if (e.button !== 0 || !activo() || viaje) return;
    const i = picar(...local(e));
    // Una conversación bajo el cursor se puede arrastrar: la órbita se congela mientras tanto.
    if (esConv(i) && !comidas.has(convDe(i).id)) { arrastre = {i, mueve: false, desde: punto(i)}; controls.enabled = false; }
  });
  renderer.domElement.addEventListener('pointerup', e => {
    const a = abajo; abajo = null;
    if (arrastre) {
      const {i, mueve, desde} = arrastre; arrastre = null; controls.enabled = true; hambre = false;
      if (mueve) {
        if (sobreAgujero(...local(e))) comer(convDe(i).id, punto(i));
        else moverEstrella(i, desde);
        return;
      }
    }
    if (!a || e.button !== 0 || !activo() || Math.hypot(e.clientX - a.x, e.clientY - a.y) > 5 || performance.now() - a.t > 500) return;
    const i = picar(...local(e));
    if (i < 0) soltar(); else if (esConv(i)) viajarA(i); else seleccionar(i);
  });
  /** Pone la estrella `i` en `p` (coordenadas del grupo): posición, etiqueta y buffer. */
  function moverEstrella(i, p) {
    pos.set(p, 3 * i);
    const k = idx[i], at = estrellas?.geometry.attributes.position;
    if (k >= 0 && at) { at.array.set(p, 3 * k); at.needsUpdate = true; }
  }
  renderer.domElement.addEventListener('pointermove', e => {
    if (arrastre) {
      if (!arrastre.mueve && abajo && Math.hypot(e.clientX - abajo.x, e.clientY - abajo.y) < 6) return;
      arrastre.mueve = true;
      // La estrella sigue al cursor en el plano que la cruza de frente a la cámara.
      const [x, y] = local(e), r = renderer.domElement, ray = new THREE.Raycaster();
      ray.setFromCamera(new THREE.Vector2(x / r.clientWidth * 2 - 1, 1 - y / r.clientHeight * 2), camera);
      const p = mundo(arrastre.i), plano = new THREE.Plane().setFromNormalAndCoplanarPoint(camera.getWorldDirection(new THREE.Vector3()), p), q = new THREE.Vector3();
      if (ray.ray.intersectPlane(plano, q)) moverEstrella(arrastre.i, q.sub(centro).toArray());
      hambre = sobreAgujero(x, y);
      renderer.domElement.style.cursor = hambre ? 'crosshair' : 'grabbing';
      tEtq = 0;
      return;
    }
    if (!activo() || abajo) return;
    if (!pide) requestAnimationFrame(() => {
      const ev = pide; pide = null; if (!ev || !activo()) return;
      const i = picar(...local(ev));
      renderer.domElement.style.cursor = i >= 0 ? 'pointer' : 'grab';
      if (i !== estado.sobre) { estado.sobre = i; pintarFoco(); tEtq = 0; }
    });
    pide = e;
  });
  renderer.domElement.addEventListener('pointerleave', () => { pide = null; if (estado.sobre >= 0) { estado.sobre = -1; pintarFoco(); tEtq = 0; } });
  controls.addEventListener('start', () => { vuelo = null; });
  function ponerEtiquetas() {
    const d = estado.datos; let k = 0;
    if (d && estrellas) {
      const p = proyectar();
      const hubsOrden = nodos.map((_, i) => i).filter(i => nodos[i][3] === TIPO.hub).sort((a, b) => d.proyectos[nodos[b][4]].c - d.proyectos[nodos[a][4]].c);
      // Prioridad: la elegida, la que está bajo el cursor, los aciertos, los hubs y lo más cercano a la cámara.
      const cerca = masCercanos(camera, pos, N, Math.max(24, cal.etiquetas * 2), ORIGEN);
      const pedidos = [estado.sel, estado.sobre, ...estado.aciertos.slice(0, 8), ...hubsOrden, ...cerca];
      etiquetasSinChoque(pedidos, {
        max: Math.min(N_ETIQUETAS, cal.etiquetas),
        cajas: cajasDePaneles(renderer.domElement, [hud, ficha]),
        medir: i => {
          if (i < 0) return null;
          const s = p(i); if (!s || s.x < 0 || s.x > renderer.domElement.clientWidth || s.y < 0 || s.y > renderer.domElement.clientHeight) return null;
          const [, , , tipo, pr, j] = nodos[i];
          const t = recorte(tipo === TIPO.hub ? d.proyectos[pr].n : tipo === TIPO.conv ? d.conversaciones[j].t || '(sin título)' : d.hechos[j].t, 34);
          return {i, x: s.x, y: s.y, tipo, t, ancho: t.length * 6.6 + 14};
        },
        poner: m => {
          const et = etiquetas[k++];
          et.el.textContent = m.t; et.el.className = 'c-etq' + (m.i === estado.sel || m.i === estado.sobre ? ' sel' : m.tipo === TIPO.hub ? ' hub' : '');
          et.o.position.set(...punto(m.i)); et.o.visible = true;
        },
      });
    }
    for (; k < N_ETIQUETAS; k++) etiquetas[k].o.visible = false;
  }

  return {
    grupo,
    estado,
    sector(s, empezando) {
      const aqui = s === 'historial';
      if (aqui) {
        grupo.visible = true; hud.hidden = false;
        if (empezando || !estado.datos) { if (N) vistaTotal(); cargar(); }
        if (!empezando) { if (N && !encuadrado) { encuadrado = true; encuadrar(); } mostrarFicha(); }
      } else {
        hud.hidden = true; ficha.hidden = true; vuelo = null; viaje = null; hambre = false;
        if (arrastre) { moverEstrella(arrastre.i, arrastre.desde); arrastre = null; controls.enabled = true; }
        if (!empezando) grupo.visible = false;
      }
    },
    cuadro(t) {
      reloj = t;
      if (!grupo.visible || !estrellas) return;
      estrellas.material.uniforms.uTime.value = t;
      estrellas.material.uniforms.uRef.value = renderer.domElement.clientHeight * 1.15;
      if (ctx.reducir()) impulsos.apagar(); else impulsos.cuadro(t, M.sector === 'historial');
      if (destellos) { estrellas.geometry.attributes.aPulso.needsUpdate = true; destellos = false; }
      if (!ctx.reducir() && t - tPulso > 2) { // las conversaciones abiertas laten
        tPulso = t;
        const a = estrellas.geometry.attributes.aPulso;
        nodos.forEach((n, i) => { if (n[3] === TIPO.conv && estado.datos.conversaciones[n[5]].abierta) a.array[idx[i]] = t; });
        a.needsUpdate = true;
      }
      if (vuelo && (M.vuelo || M.viaje)) { vuelo.t0 = t; vuelo.desde = null; } // espera a que termine el viaje grande: nunca le pelea la cámara
      else if (vuelo) {
        vuelo.desde ??= {pos: camera.position.clone(), tgt: controls.target.clone()};
        const k = Math.min(1, (t - vuelo.t0) / vuelo.dur), e = k < .5 ? 4 * k * k * k : 1 - (-2 * k + 2) ** 3 / 2;
        camera.position.lerpVectors(vuelo.desde.pos, vuelo.hasta.pos, e); controls.target.lerpVectors(vuelo.desde.tgt, vuelo.hasta.tgt, e);
        if (k >= 1) vuelo = null;
      }
      agujero.cuadro(t, camera, hambre);
      const T = estrellas.geometry.attributes.aSize, tam = estrellas.userData.tam;
      for (const [id, c] of comidas) {
        const i = nodoDeConversacion(id);
        if (i < 0) { if (c.hecha || c.t0 === null) comidas.delete(id); continue; }
        if (c.t0 === null) { if (M.sector !== 'historial' || M.vuelo) continue; c.t0 = t + c.espera; c.desde = punto(i); }
        const f = (t - c.t0) / T_COMER;
        if (f < 0 || c.hecha) continue;
        if (f >= 1) { c.hecha = true; agujero.destello(t); moverEstrella(i, medio.toArray()); T.array[idx[i]] = 0; T.needsUpdate = true; devorar(id, convDe(i).t); continue; }
        // Espiral que se cierra y acelera al acercarse al horizonte.
        const [x, y, z] = c.desde, dx = x - medio.x, dz = z - medio.z, s = (1 - f) ** 1.7, q = f * f * Math.PI * 3.2;
        moverEstrella(i, [medio.x + (dx * Math.cos(q) - dz * Math.sin(q)) * s, medio.y + (y - medio.y) * s, medio.z + (dx * Math.sin(q) + dz * Math.cos(q)) * s]);
        T.array[idx[i]] = tam[idx[i]] * (1 + f * .6) * (1 - f) ** .5; T.needsUpdate = true;
      }
      if (viaje) {
        const f = Math.min(1, (t - viaje.t0) / T_VIAJE);
        if (idx[viaje.i] >= 0) { T.array[idx[viaje.i]] = tam[idx[viaje.i]] * (1.6 + 5 * f * f); T.needsUpdate = true; }
        if (f >= 1) { const id = viaje.id; viaje = null; pintar(); Promise.resolve(ctx.abrirConversacion(id)).then(() => M.verSistema?.('principal')); } // a las órbitas, frente a su director
      }
      estado.girando = giro.cuadro(M.sector === 'historial' && !M.vuelo && !vuelo && !ctx.reducir() && ctx.prefs().girar,
        estado.sel >= 0 || estado.sobre >= 0 || !!estado.busqueda || document.activeElement === campo);
      if (t - tEtq > .15) { tEtq = t; ponerEtiquetas(); }
    },
    soltar: () => activo() && soltar(),
    enfocarBusqueda() { campo.focus(); campo.select(); },
    /** Desde la lista del panel «Historial»: la cámara va a esa conversación. */
    enfocarConversacion(id) { const i = nodoDeConversacion(id); if (i < 0) return false; seleccionar(i); return true; },
    /** Conversaciones que tocaron ese archivo (carga el historial si hace falta). */
    async conversacionesDe(ruta) {
      if (!estado.datos) await cargar();
      const k = ruta.toLowerCase();
      return (estado.datos?.conversaciones ?? []).filter(c => c.archivos.some(a => a.toLowerCase() === k));
    },
    cargar,
    seleccionar,
    picar,
    calidad(n) {
      const antes = cal; cal = calidadDe(n);
      if (cal.impulsos !== impulsos.maximo()) impulsos.tamano(cal.impulsos);
      impulsos.resolucion(renderer.getPixelRatio());
      if (estrellas) { estrellas.material.uniforms.uPix.value = renderer.getPixelRatio(); estrellas.material.uniforms.uHalo.value = cal.halo; }
      if (estado.datos && cal.arcos !== antes.arcos) construir(estado.datos);
      tEtq = 0;
    },
    medidas: () => estado.datos ? {nodos: N, aristas: impulsos.aristas(), mostrando: N, total: N} : null,
    enPantalla,
    nodoDeConversacion,
    /** Los datos al día de una conversación (para «ver en 3D lo que tocó»). */
    async conversacion(id) { await cargar(); return estado.datos?.conversaciones.find(c => c.id === id) ?? null; },
    diagnostico: () => ({girando: !!estado.girando, chispas: impulsos.activos(), pool: impulsos.maximo(), aristas: impulsos.aristas(), nodos: N, conversaciones: estado.datos?.conversaciones.length ?? 0, hechos: estado.datos?.hechos.length ?? 0, compartidos: estado.datos?.compartidos.length ?? 0,
      sel: estado.sel, pickMs: estado.pickMs, visible: grupo.visible, etiquetas: etiquetas.filter(e => e.o.visible).length,
      agujero: grupo.visible ? (({x, y, r}) => {const b = renderer.domElement.getBoundingClientRect(); return {x: b.left + x, y: b.top + y, r};})(agujeroEnPantalla()) : null,
      cayendo: [...comidas.values()].filter(c => !c.hecha).length, viajando: !!viaje}),
  };
}
