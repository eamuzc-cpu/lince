/* Constelación de Archivos (v19): los .md de la bóveda como un «cerebro» 3D sobre el mapa de órbitas.
   El diseño (posiciones, árbol, enlaces) viene ya calculado del servidor; aquí solo se dibuja y se explora.
   Pocas llamadas de dibujo (1 Points + 1 InstancedMesh + una LineSegments por capa), picking en pantalla y un pool fijo de
   etiquetas. Los buffers se crean al entrar por primera vez y se liberan al reconstruir. */

export const ORIGEN = [-480, 1450, -100];
export const ORIGEN_MEMORIA = [240, 2900, -100];
/** La paleta del cerebro de Memoria: cálida, para reconocerlo de un vistazo. */
export const PALETA_MEMORIA = ['#F2B35E', '#E5788A', '#A8D36B', '#F0D06A', '#D98BD6', '#7FD6B4', '#F29A6B', '#C9C27A'];
export const PALETA = ['#E59A38', '#4CC9B0', '#8FB8DE', '#B79CF2', '#8CC36A', '#E58FB0', '#D9C36A', '#79A8F0', '#D29A7A', '#A9B6B9', '#66CBD6', '#E0716B'];
import {crearImpulsos} from '/impulsos3d.js';
import {abrirLista} from '/lista3d.js';
const N_ETIQUETAS = 32, RADIO_PICK = 14, MAX_ENLACES_MACRO = 1400;
/** Calidad 1–5. La 3 es el aspecto de siempre (32 etiquetas, arcos de 18 tramos, resolución nativa y sin tope de cuadros). */
export const CALIDAD = [
  {impulsos: 24, etiquetas: 12, arcos: 8, pixel: d => Math.min(d, 2) * .7, fps: 30, halo: 0},
  {impulsos: 64, etiquetas: 20, arcos: 12, pixel: d => Math.min(d, 1), fps: 30, halo: .12},
  {impulsos: 128, etiquetas: 32, arcos: 18, pixel: d => Math.min(d, 2), fps: 0, halo: .22},
  {impulsos: 192, etiquetas: 32, arcos: 24, pixel: d => Math.min(d * 1.25, 2), fps: 0, halo: .3},
  {impulsos: 256, etiquetas: 32, arcos: 32, pixel: d => Math.min(d * 1.5, 2), fps: 0, halo: .4},
];
export const calidadDe = n => CALIDAD[Math.max(1, Math.min(5, Math.round(n) || 3)) - 1];
const NIVEL = {hub: 0, carpeta: 1, nota: 2};

/** Quita la cabecera YAML de un .md para mostrarlo formateado. */
export const sinCabecera = t => t.replace(/^---\r?\n[\s\S]*?\r?\n(---|\.\.\.)\r?\n/, '');

/** Clave de ruta para comparar en Windows: absoluta, con `\` y en minúsculas. */
export const claveRuta = r => r.replace(/\//g, '\\').replace(/\\+$/, '').toLowerCase();

/** Suma luz sin tocar el alfa del lienzo (que es transparente): así nada deja manchas negras al apagarse. */
export const mezcla = THREE => ({transparent: true, depthWrite: false, blending: THREE.CustomBlending, blendSrc: THREE.SrcAlphaFactor, blendDst: THREE.OneFactor, blendSrcAlpha: THREE.ZeroFactor, blendDstAlpha: THREE.OneFactor});
/** Estrellas redondas y nítidas en cualquier densidad de pantalla, con halo y pulso (`aPulso` = instante del último toque). */
export const materialEstrellas = (THREE, pixelRatio, reloj, halo = .22) => new THREE.ShaderMaterial({
    uniforms: {uPix: {value: pixelRatio}, uTime: {value: reloj}, uRef: {value: 800}, uHalo: {value: halo}},
    vertexShader: `attribute vec3 aColor; attribute float aSize; attribute float aAlpha; attribute float aPulso;
      uniform float uPix; uniform float uTime; uniform float uRef; varying vec3 vC; varying float vA;
      void main(){ vec4 mv = modelViewMatrix * vec4(position, 1.0);
        float k = clamp(1.0 - (uTime - aPulso) / 1.8, 0.0, 1.0);
        float piel = 1.0;
        if (aPulso < -500.0) { // la piel del cerebro: casi nada por detrás, y más luz en el borde (la silueta)
          vec3 n = (position - vec3(position.x < 0.0 ? -66.0 : 66.0, -4.0, 0.0)) / vec3(10000.0, 16384.0, 46225.0);
          float f = dot(normalize(normalMatrix * n), -normalize(mv.xyz));
          piel = smoothstep(-0.25, 0.25, f) * (1.0 + 1.5 * pow(1.0 - abs(f), 3.0)) + 0.07;
        }
        gl_PointSize = clamp(aSize * (1.0 + 1.8 * k) * uRef / -mv.z, 2.0, 46.0) * uPix;
        vC = mix(aColor, vec3(1.0), k * 0.65); vA = min(1.0, aAlpha * piel + k);
        gl_Position = projectionMatrix * mv; }`,
    fragmentShader: `uniform float uHalo; varying vec3 vC; varying float vA;
      void main(){ float d = length(gl_PointCoord - 0.5) * 2.0; if (d > 1.0) discard;
        float i = ((1.0 - smoothstep(0.36, 0.52, d)) + exp(-d * d * 5.0) * uHalo) * vA;
        gl_FragColor = vec4(vC * i, i); }`,
    transparent: true, depthWrite: false, blending: THREE.CustomBlending, blendSrc: THREE.OneFactor, blendDst: THREE.OneFactor,
    blendSrcAlpha: THREE.ZeroFactor, blendDstAlpha: THREE.OneFactor,
});
/** FNV-1a de 32 bits: para dar siempre el mismo tono y la misma variación a una ruta. */
const hash = t => { let h = 0x811c9dc5; for (let i = 0; i < t.length; i++) h = Math.imul(h ^ t.charCodeAt(i), 0x01000193); return h >>> 0; };
/** Color de una rama (carpeta): la familia del proyecto con un matiz (±45°) y una luz propios de su ruta. */
function tonoRama(THREE, base, clave) {
  const h = hash(clave.toLowerCase()), c = {};
  base.getHSL(c, THREE.SRGBColorSpace);
  const matiz = ((h & 1023) / 1023 - .5) * .25, luz = (((h >>> 10) & 1023) / 1023 - .5) * .32;
  return new THREE.Color().setHSL((c.h + matiz + 1) % 1, Math.min(1, c.s + .12), Math.max(.48, Math.min(.84, c.l + luz)), THREE.SRGBColorSpace);
}

/** Giro lento y continuo alrededor del cerebro (una vuelta en ~75 s). Cualquier gesto lo pausa; vuelve tras 6 s de calma. */
export function crearGiro({THREE, camera, controls, centro}) {
  const VUELTA = 75, CALMA = 6000, vertical = new THREE.Vector3(0, 1, 0), v = new THREE.Vector3(), eje = new THREE.Vector3();
  let ultimoGesto = -CALMA, antes = 0, arrastrando = false;
  controls.addEventListener('start', () => { arrastrando = true; });
  controls.addEventListener('end', () => { arrastrando = false; ultimoGesto = performance.now(); });
  return {
    /** `permitido`: sector a la vista y sin «Reducido»; `ocupado`: algo pide quietud (ficha, búsqueda, cursor sobre una estrella). */
    cuadro(permitido, ocupado) {
      const ahora = performance.now(), dt = Math.min(.5, antes ? (ahora - antes) / 1000 : 0);
      antes = ahora;
      if (ocupado || arrastrando) ultimoGesto = ahora;
      if (!permitido || ahora - ultimoGesto < CALMA) return false;
      const c = centro(), paso = dt * 2 * Math.PI / VUELTA;
      for (const p of [camera.position, controls.target]) p.sub(c).applyAxisAngle(vertical, paso).add(c);
      // Si la vista quedó casi de canto, sube despacio hasta una inclinación legible.
      v.copy(camera.position).sub(controls.target);
      const alto = Math.asin(v.y / (v.length() || 1));
      if (alto < .5) { eje.crossVectors(v, vertical).normalize(); camera.position.copy(controls.target).add(v.applyAxisAngle(eje, Math.min(.5 - alto, dt * .12))); }
      return true;
    },
  };
}

/** Rectángulos de los paneles visibles, en coordenadas del lienzo. */
export function cajasDePaneles(lienzo, paneles) {
  const base = lienzo.getBoundingClientRect();
  return paneles.filter(el => !el.hidden).map(el => { const r = el.getBoundingClientRect(); return [r.left - base.left, r.top - base.top, r.right - base.left, r.bottom - base.top]; });
}

/**
 * Reparte etiquetas por prioridad sin que se pisen en pantalla (la primera que llega se queda el sitio).
 * `pedidos`: identificadores de más a menos importante (el elegido, el que está bajo el cursor, los hubs, los cercanos).
 * `medir(id)`: `{x, y, ancho, …}` en píxeles de pantalla, o null si ese nodo no se ve. `poner(m)`: dibuja la
 * etiqueta. `cajas`: las ya ocupadas (paneles y etiquetas anteriores); se amplía con las nuevas. Devuelve cuántas puso.
 */
export function etiquetasSinChoque(pedidos, {max, medir, poner, cajas = []}) {
  let puestas = 0;
  for (const id of pedidos) {
    if (puestas >= max) break;
    const m = medir(id);
    if (!m) continue;
    const caja = [m.x - m.ancho / 2, m.y - 28, m.x + m.ancho / 2, m.y - 6];
    if (cajas.some(c => caja[0] < c[2] && caja[2] > c[0] && caja[1] < c[3] && caja[3] > c[1])) continue;
    poner(m);
    cajas.push(caja);
    puestas++;
  }
  return puestas;
}

/** Nodos a menos de `tope` etiquetas de la cámara, del más cercano al más lejano (para la última prioridad). `origen`
 *  es el desplazamiento del grupo al que pertenecen las posiciones locales. */
export function masCercanos(camera, pos, n, tope, origen = [0, 0, 0]) {
  if (!n || !tope) return [];
  const idx = [], dist = [];
  for (let i = 0; i < n; i++) {
    const dx = pos[3 * i] + origen[0] - camera.position.x, dy = pos[3 * i + 1] + origen[1] - camera.position.y, dz = pos[3 * i + 2] + origen[2] - camera.position.z;
    const d = dx * dx + dy * dy + dz * dz;
    if (dist.length >= tope && d >= dist[dist.length - 1]) continue;
    let lo = 0, hi = dist.length;
    while (lo < hi) { const m = (lo + hi) >> 1; if (dist[m] <= d) lo = m + 1; else hi = m; }
    dist.splice(lo, 0, d); idx.splice(lo, 0, i);
    if (idx.length > tope) { idx.pop(); dist.pop(); }
  }
  return idx;
}

/** El HUD empieza plegado (solo el buscador, para no tapar el mapa); el botón lo abre y se recuerda. */
export function plegable(h, hud) {
  const b = h('button', {type: 'button', class: 'c-btn c-mini c-plegar'});
  const poner = abierto => {
    hud.classList.toggle('plegado', !abierto); b.textContent = abierto ? '▾' : '▸';
    b.title = abierto ? 'Ocultar controles' : 'Más controles'; b.setAttribute('aria-label', b.title); b.setAttribute('aria-expanded', String(abierto));
  };
  b.addEventListener('click', () => { const abierto = hud.classList.contains('plegado'); localStorage.setItem('lince.hud', abierto ? '1' : '0'); poner(abierto); });
  hud.firstElementChild.append(b);
  poner(localStorage.getItem('lince.hud') === '1');
}

export function crearArchivos(ctx) {
  const {THREE, CSS2DObject, scene, camera, renderer, controls, M, h, contenedor} = ctx;
  // El mismo módulo es el cerebro de Archivos y el de Memoria: cambian el sector, el sitio, los colores y de dónde salen los datos.
  const SECTOR = ctx.sector ?? 'archivos', sitio = ctx.origen ?? ORIGEN, paleta = ctx.paleta ?? PALETA, boveda = SECTOR === 'archivos';
  const grupo = new THREE.Group(); grupo.position.set(...sitio); grupo.visible = false; scene.add(grupo);
  const centro = new THREE.Vector3(...sitio);
  const estado = {datos: null, texto: '', alcance: 'boveda', terceros: false, capas: {arbol: true, enlaces: true, menciones: true, tags: false, graphify: true}, grafos: [], detalle: null, gsel: -1, sel: -1, sobre: -1, aislado: -1,
    busqueda: '', aciertos: [], acierto: -1, sucio: false, cargando: false, pickMs: 0, pulsos: 0, tocados: 0,
    fecha: 'todo', huerfanas: false, revisar: false, desde: -1, ruta: null, visita: null, carpeta: null};
  let tocadasHoy = new Set(), listaAbierta = null, posibles = new Map();
  const TIPOS_IMPLICITOS = ['mención', 'relacionada', 'etiqueta'], MAX_IMPLICITOS = 1800;
  const grafo = {puntos: null, lineas: null, items: [], pos: null};
  let cal = calidadDe(ctx.prefs?.().calidad), destellos = false;
  const giro = crearGiro({THREE, camera, controls, centro: () => centro});
  // Sinapsis (v27): un rayo corto salta hasta la estrella de la nota que un agente leyó. Pool fijo de 6; fuera de este sector
  // las lecturas se acumulan (hasta 12) y destellan al entrar.
  const RAYOS = Array.from({length: 6}, () => {
    const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.BufferAttribute(new Float32Array(7 * 3), 3));
    const l = new THREE.Line(g, new THREE.LineBasicMaterial({color: 0xffffff, transparent: true, opacity: 0, blending: THREE.AdditiveBlending, depthWrite: false}));
    const chispas = new THREE.Points(g, new THREE.PointsMaterial({color: 0xffffff, size: 6, sizeAttenuation: false, transparent: true, opacity: 0, blending: THREE.AdditiveBlending, depthWrite: false}));
    l.visible = chispas.visible = false; l.frustumCulled = chispas.frustumCulled = false; grupo.add(l, chispas); return {l, chispas, t0: -9};
  });
  // Hilos de impacto (v30): al editar una nota, líneas ámbar hacia las notas enlazadas a ella (hasta 12), 2,5 s.
  const MAXH = 12, hPos = new Float32Array(MAXH * 6), hGeo = new THREE.BufferGeometry();
  hGeo.setAttribute('position', new THREE.BufferAttribute(hPos, 3).setUsage(THREE.DynamicDrawUsage));
  const hilos = new THREE.LineSegments(hGeo, new THREE.LineBasicMaterial({color: 0xE59A38, transparent: true, opacity: 0, blending: THREE.AdditiveBlending, depthWrite: false}));
  hilos.visible = false; hilos.frustumCulled = false; hilos.userData.t0 = -9; grupo.add(hilos);
  const pendientes = new Set();
  estado.max = ctx.prefs?.().max ?? 0;
  estado.fijas = new Set();
  const impulsos = crearImpulsos({
    THREE, grupo, material: () => materialEstrellas(THREE, renderer.getPixelRatio(), reloj, cal.halo),
    permitida: e => (e.capa === 'calloso' || estado.capas[e.capa]) && (estado.aislado < 0 || proy[e.a] === estado.aislado || proy[e.b] === estado.aislado),
    alLlegar(nodo, fuerza) { // la nota destella (sin tapar un destello más fuerte, como el de un `tocado`)
      const k = indiceEst[nodo], a = estrellas?.geometry.attributes.aPulso;
      if (k >= 0 && a && reloj - 1.5 + .3 * fuerza > a.array[k]) { a.array[k] = reloj - 1.5 + .3 * fuerza; destellos = true; }
    },
  });
  let hubProy = [], N = 0, pos, tipo, proy, padre, arch, deNota, vecinos, hijos, porRuta, estrellas = null, hubs = null, hubDe = [], capas = {}, colores = [], alfas, escalaEst, indiceEst;
  let rama = [], ocultas = new Set(), anim = null, luzDe, reloj = 0, vuelo = null, tReintento = 0, tRefresco = 0, tEtiquetas = 0, pideSobre = null, radioNube = 230, encuadrado = false;
  impulsos.tamano(cal.impulsos); // aquí: su material usa `reloj`

  /* ---------- DOM: HUD, ficha y etiquetas ---------- */
  const cuenta = h('span', {class: 'c-cuenta', 'aria-live': 'polite'});
  const campo = h('input', {type: 'search', class: 'c-buscar', placeholder: 'Buscar notas (Ctrl+F)', 'aria-label': 'Buscar en la constelación'});
  const info = h('div', {class: 'c-info', role: 'status', 'aria-live': 'polite'});
  const btn = (texto, titulo, f, clase = '') => h('button', {type: 'button', class: ('c-btn ' + clase).trim(), title: titulo, text: texto, onclick: f});
  const alterna = (clave, texto, titulo) => {
    const b = h('button', {type: 'button', class: 'c-btn c-capa', title: titulo, 'aria-pressed': String(clave === 'terceros' ? estado.terceros : estado.capas[clave]), text: texto});
    b.addEventListener('click', () => {
      if (clave === 'terceros') { estado.terceros = !estado.terceros; b.setAttribute('aria-pressed', String(estado.terceros)); cargar(); return; }
      estado.capas[clave] = !estado.capas[clave]; b.setAttribute('aria-pressed', String(estado.capas[clave])); impulsos.apagar();
      if (clave === 'graphify') { if (grafo.lineas) grafo.lineas.visible = grafo.puntos.visible = estado.capas.graphify; return; }
      pintar();
    });
    return b;
  };
  // La raíz del cerebro: la carpeta de la pestaña (por defecto: sigue a la pestaña que abras), la bóveda o una carpeta tuya.
  const optRuta = h('option', {value: 'ruta', text: 'Otra carpeta…'});
  const alcance = h('select', {class: 'c-sel', 'aria-label': 'Alcance de la constelación'}, h('option', {value: 'pestana', text: 'Carpeta de esta pestaña'}), h('option', {value: 'boveda', text: 'Toda la bóveda'}), optRuta);
  const guardada = boveda ? JSON.parse(localStorage.getItem('lince.cerebro-raiz') ?? 'null') : null;
  const pintarRuta = () => { optRuta.textContent = estado.raizRuta ? `📁 ${estado.raizRuta.split(/[\\/]/).filter(Boolean).at(-1)} (cambiar…)` : 'Otra carpeta…'; optRuta.title = estado.raizRuta ?? ''; };
  estado.alcance = guardada?.alcance ?? 'pestana'; estado.raizRuta = guardada?.ruta ?? null;
  if (estado.alcance === 'ruta' && !estado.raizRuta) estado.alcance = 'pestana';
  alcance.value = estado.alcance; pintarRuta();
  const qAlcance = () => estado.alcance + (estado.alcance === 'ruta' ? '&ruta=' + encodeURIComponent(estado.raizRuta) : '');
  const fijarAlcance = (a, ruta = estado.raizRuta) => {
    estado.alcance = a; estado.raizRuta = ruta; alcance.value = a; pintarRuta();
    localStorage.setItem('lince.cerebro-raiz', JSON.stringify({alcance: a, ruta}));
    encuadrado = false; soltar(); cargar();
  };
  alcance.addEventListener('change', () => {
    if (alcance.value !== 'ruta' || !ctx.elegirCarpeta) return fijarAlcance(alcance.value);
    alcance.value = estado.alcance; // hasta que elijas: si cancelas, queda la raíz de antes
    ctx.elegirCarpeta(r => fijarAlcance('ruta', r));
  });
  const avisos = h('div', {class: 'c-info c-aviso', role: 'status'});
  const ocultasEl = h('div', {class: 'c-ocultas', 'aria-label': 'Coincidencias en notas que no se dibujan'});
  const hud = h('div', {class: 'c-hud', hidden: '', role: 'region', 'aria-label': 'Controles de la constelación'},
    h('div', {class: 'c-fila'}, campo, cuenta, btn('◀', 'Coincidencia anterior', () => saltar(-1), 'c-mini'), btn('▶', 'Coincidencia siguiente', () => saltar(1), 'c-mini')),
    h('div', {class: 'c-fila'}, alcance, btn('Encuadrar', 'Ver toda la constelación', () => { soltar(); encuadrar(); }), btn('Refrescar', 'Volver a leer el disco', () => cargar(true))),
    h('div', {class: 'c-fila'}, alterna('arbol', 'Árbol', 'Carpetas y proyectos'), alterna('enlaces', 'Enlaces', 'Wikilinks y enlaces .md'), alterna('menciones', 'Menciones', 'Notas que se nombran sin enlazarse, `related:` y etiquetas raras (punteado)'), alterna('tags', 'Etiquetas', 'Notas que comparten #etiqueta'), alterna('graphify', 'Graphify', 'Comunidades de los grafos de código (graphify-out)'), alterna('terceros', 'Terceros', 'Incluir docs de código de terceros')),
    ocultasEl, info, avisos);
  // Filtros y revisión: atenúan lo que no cumple (no recalculan nada).
  const fechaSel = h('select', {class: 'c-sel', 'aria-label': 'Filtrar por fecha'}, ...[['todo', 'Cualquier fecha'], ['hoy', 'Tocado hoy'], ['7', 'Últimos 7 días'], ['30', 'Últimos 30 días']].map(([value, text]) => h('option', {value, text})));
  fechaSel.addEventListener('change', () => { estado.fecha = fechaSel.value; tocadasHoy = new Set((ctx.tocadosHoy?.() ?? []).map(claveRuta)); filtrar(); });
  const huerfanasBtn = h('button', {type: 'button', class: 'c-btn c-capa', 'aria-pressed': 'false', title: 'Solo las notas sin enlaces', text: 'Huérfanas'});
  huerfanasBtn.addEventListener('click', () => { estado.huerfanas = !estado.huerfanas; huerfanasBtn.setAttribute('aria-pressed', String(estado.huerfanas)); filtrar(); });
  const filtrado = h('div', {class: 'c-info', role: 'status', 'aria-live': 'polite'});
  hud.append(h('div', {class: 'c-fila'}, fechaSel, huerfanasBtn,
    btn('Revisar', 'Nuevas, más conectadas e higiene de la memoria', () => { soltar(); estado.revisar = true; mostrarFicha(); }),
    btn('Lista', 'Todas las notas en una tabla, con teclado', () => mostrarLista())));
  hud.append(filtrado);
  const ficha = h('aside', {class: 'c-ficha', hidden: '', 'aria-label': 'Ficha de la nota'});
  if (!boveda) { // en Memoria no hay alcance, terceros, Graphify ni máximo de nodos
    alcance.hidden = true;
    for (const b of hud.querySelectorAll('.c-capa')) if (['Graphify', 'Terceros'].includes(b.textContent)) b.hidden = true;
    campo.placeholder = 'Buscar en la memoria (Ctrl+F)'; hud.setAttribute('aria-label', 'Controles del cerebro de Memoria');
  }
  contenedor.append(hud, ficha);
  plegable(h, hud);
  campo.addEventListener('input', () => buscar(campo.value));
  campo.addEventListener('keydown', e => {
    if (e.key === 'Enter') { e.preventDefault(); saltar(e.shiftKey ? -1 : estado.acierto < 0 ? 0 : 1); }
    else if (e.key === 'Escape') { e.stopPropagation(); if (campo.value) { campo.value = ''; buscar(''); } else campo.blur(); }
  });
  // Enter sin coincidencias a la vista: se trae la primera oculta.
  campo.addEventListener('keydown', e => { if (e.key === 'Enter' && !estado.aciertos.length) ocultasEl.querySelector('button')?.click(); });

  const etiquetas = Array.from({length: N_ETIQUETAS}, () => {
    const el = h('div', {class: 'c-etq'}), o = new CSS2DObject(el);
    o.visible = false; o.center.set(.5, 1.35); grupo.add(o);
    return {el, o};
  });

  /* ---------- datos ---------- */
  const absDe = r => `${estado.datos.raiz.replace(/[\\/]+$/, '')}\\${r.replace(/\//g, '\\')}`;
  const rutaAbs = k => estado.datos.archivos[k].abs ?? absDe(estado.datos.archivos[k].r);
  const nombreProy = i => estado.datos.proyectos[i]?.n ?? '';
  const DIA = 86400000;
  const filtrando = () => estado.fecha !== 'todo' || estado.huerfanas;
  /** ¿La nota `k` pasa los filtros de fecha y huérfanas? */
  function pasa(k) {
    const a = estado.datos.archivos[k];
    if (estado.huerfanas && a.k > 0) return false;
    if (estado.fecha === 'todo') return true;
    const desde = estado.fecha === 'hoy' ? new Date().setHours(0, 0, 0, 0) : Date.now() - Number(estado.fecha) * DIA;
    return a.m * 1000 >= desde || (estado.fecha === 'hoy' && tocadasHoy.has(claveRuta(rutaAbs(k))));
  }
  function filtrar() {
    const d = estado.datos;
    const n = d && filtrando() ? d.archivos.reduce((s, _, k) => s + pasa(k), 0) : 0;
    // Con un máximo de nodos, los enlaces (y por tanto las huérfanas) se cuentan solo entre las dibujadas.
    filtrado.textContent = d && filtrando() ? `${n.toLocaleString('es-CL')} notas cumplen el filtro${estado.huerfanas && d.ocultas?.length ? ' (entre las dibujadas)' : ''}` : '';
    pintar();
  }
  const claveVisita = () => `lince.visita:${SECTOR}:${claveRuta(estado.datos.raiz)}`;
  /** Notas nuevas o cambiadas desde la última vez que saliste de esta constelación (las más recientes primero). */
  const nuevas = () => !estado.visita ? [] : estado.datos.archivos.map((a, k) => k).filter(k => estado.datos.archivos[k].m * 1000 > estado.visita).sort((x, y) => estado.datos.archivos[y].m - estado.datos.archivos[x].m);
  function destellarNuevas() {
    if (!estrellas || ctx.reducir()) return;
    const a = estrellas.geometry.attributes.aPulso;
    for (const k of nuevas().slice(0, 80)) a.array[k] = reloj - .6; // pulso suave, una vez
    a.needsUpdate = true;
  }
  function mostrarLista() {
    const d = estado.datos; if (!d) return;
    listaAbierta?.cerrar();
    listaAbierta = abrirLista({
      h, notas: d.archivos.map((a, k) => ({nodo: deNota[k], ruta: a.r, titulo: a.t, proyecto: nombreProy(proy[deNota[k]]), mtime: a.m, enlaces: a.k})),
      elegir: n => seleccionar(n.nodo), leer: n => { seleccionar(n.nodo); leer(arch[n.nodo]); }, alCerrar: () => { listaAbierta = null; },
    });
  }
  /** El camino más corto de enlaces entre dos notas (sin dirección), o null. */
  function caminoEntre(a, b) {
    const previo = new Map([[a, -1]]), cola = [a];
    for (let q = 0; q < cola.length; q++) {
      const x = cola[q];
      if (x === b) { const camino = []; for (let y = b; y >= 0; y = previo.get(y)) camino.push(y); return camino.reverse(); }
      for (const v of vecinos[x] ?? []) if (!previo.has(v)) { previo.set(v, x); cola.push(v); }
    }
    return null;
  }
  /** Los enlaces que nadie escribió de la nota seleccionada. */
  function listaPosibles(i) {
    const v = posibles.get(i) ?? [], d = estado.datos;
    if (!v.length) return [];
    return [h('h4', {text: `Posibles enlaces (${v.length})`}), h('ul', {class: 'c-vecinos'}, ...v.slice(0, 25).map(([j, t]) => h('li', {}, h('button', {type: 'button', title: d.archivos[arch[j]].r, onclick: () => seleccionar(j)}, h('span', {text: d.archivos[arch[j]].t}), h('small', {text: TIPOS_IMPLICITOS[t]})))))];
  }
  /** Títulos casi iguales: la misma clave sin tildes ni signos, o a una letra de distancia (solo los largos). */
  function casiIguales() {
    const d = estado.datos, clave = t => t.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '').replace(/s$/, '');
    const l = d.archivos.map((a, k) => [clave(a.t), k]).filter(x => x[0].length >= 6).sort((a, b) => a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0);
    const unaLetra = (a, b) => { if (a.length < 10 || Math.abs(a.length - b.length) > 1) return false; let i = 0; while (i < a.length && a[i] === b[i]) i++; return a.slice(i + (a.length >= b.length)) === b.slice(i + (b.length >= a.length)) && !/\d/.test((a[i] ?? '') + (b[i] ?? '')); };
    const out = [];
    for (let x = 1; x < l.length; x++) {
      const [a, ka] = l[x - 1], [b, kb] = l[x];
      if ((a === b && d.archivos[ka].t.toLowerCase() !== d.archivos[kb].t.toLowerCase()) || (a !== b && unaLetra(a, b))) out.push(ka, kb);
    }
    return [...new Set(out)];
  }
  /* ---------- «Enlazar»: las menciones se convierten en wikilinks SOLO al pedirlo (con respaldo y deshacer) ---------- */
  const enlazado = {cargando: false, cambios: null, total: 0, ultimo: null, aviso: ''};
  async function pedirMenciones() {
    enlazado.cargando = true; enlazado.aviso = ''; mostrarFicha();
    try {
      const r = await fetch('/api/constelacion/menciones');
      if (!r.ok) throw new Error(await r.text());
      const d = await r.json(); enlazado.cambios = d.cambios; enlazado.total = d.total;
    } catch (e) { enlazado.aviso = String(e.message ?? e).slice(0, 160); }
    enlazado.cargando = false; if (estado.revisar) mostrarFicha();
  }
  async function escribirEnBoveda(url, cuerpo, ok) {
    enlazado.cargando = true; enlazado.aviso = 'Escribiendo…'; mostrarFicha();
    try {
      const r = await fetch(url, {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify(cuerpo)});
      if (!r.ok) throw new Error(await r.text());
      ok(await r.json());
      enlazado.cambios = null;
      await cargar(true);
      estado.revisar = true; estado.sel = -1;
    } catch (e) { enlazado.aviso = String(e.message ?? e).slice(0, 160); }
    enlazado.cargando = false; mostrarFicha();
  }
  const convertir = cambios => escribirEnBoveda('/api/constelacion/enlazar', {cambios: cambios.map(({ruta, destino, mtime_ns, size, hash}) => ({ruta, destino, mtime_ns, size, hash}))}, d => {
    enlazado.ultimo = d.aplicados ? d.id : null;
    enlazado.aviso = `${d.aplicados} enlace(s) escritos.${d.omitidos.length ? ` ${d.omitidos.length} nota(s) omitidas: ${d.omitidos[0].motivo}.` : ''}`;
  });
  const deshacer = () => escribirEnBoveda('/api/constelacion/enlazar/deshacer', {id: enlazado.ultimo}, d => {
    enlazado.ultimo = null;
    enlazado.aviso = `${d.restaurados} nota(s) restauradas.${d.sin_tocar.length ? ` ${d.sin_tocar.length} se editaron después y no se tocaron.` : ''}${d.no_escritas?.length ? ` ${d.no_escritas.length} no se llegaron a escribir (no hubo cambio que deshacer).` : ''}`;
  });
  function seccionEnlazar() {
    const c = enlazado.cambios, porNota = new Map();
    for (const x of c ?? []) { if (!porNota.has(x.ruta)) porNota.set(x.ruta, []); porNota.get(x.ruta).push(x); }
    return [h('h4', {text: 'Menciones sin enlazar'}),
      h('p', {class: 'c-meta', role: 'status', text: enlazado.aviso || (c ? `${c.length} cambios listos${enlazado.total > c.length ? ` (hay ${enlazado.total} menciones; van de a 50)` : ''}. Nada se escribe sin pulsar.` : 'Convierte menciones en [[enlaces]]: primero verás cada cambio.')}),
      h('div', {class: 'c-acciones'},
        ...(c?.length ? [btn(`Convertir las ${c.length}`, 'Respalda las notas y escribe los enlaces', () => convertir(c), 'c-pri')] : [btn(enlazado.cargando ? 'Buscando…' : 'Ver propuestas', 'Solo lee: muestra cada cambio', pedirMenciones)]),
        ...(enlazado.ultimo ? [btn('Deshacer', 'Restaurar las notas del último lote (si no las editaste después)', deshacer)] : [])),
      ...[...porNota].map(([ruta, v]) => h('details', {class: 'c-cambio'},
        h('summary', {text: `${v[0].titulo} · ${v.length}`}),
        h('p', {class: 'c-ruta', text: ruta}),
        ...v.map(x => h('div', {class: 'c-diff'}, h('del', {text: x.antes}), h('ins', {text: x.despues}))),
        btn('Convertir en enlaces', 'Solo esta nota', () => convertir(v))))];
  }

  /* ---------- puente con el árbol de Archivos ---------- */
  const notasBajo = abs => { const pre = claveRuta(abs) + '\\'; return porRuta ? [...porRuta].filter(([r]) => r.startsWith(pre)).map(([, i]) => i) : []; };
  /** Encuadra las notas de una carpeta (el racimo con su color) y atenúa el resto. `false`: no hay ninguna en el cerebro. */
  function enfocarCarpeta(abs) {
    const nodos = notasBajo(abs);
    if (!nodos.length) return false;
    soltar();
    const medio = new THREE.Vector3();
    for (const i of nodos) medio.add(mundo(i));
    medio.divideScalar(nodos.length);
    let radio = 20;
    for (const i of nodos) radio = Math.max(radio, mundo(i).distanceTo(medio));
    estado.carpeta = {nombre: abs.split(/[\\/]/).pop(), nodos: new Set(nodos)};
    pintar(); mostrarFicha();
    volar(medio, Math.max(150, Math.min(distanciaTotal(), radio * 3)));
    return true;
  }
  function fichaCarpeta() {
    const d = estado.datos, {nombre, nodos} = estado.carpeta, cerrar = btn('×', 'Soltar (Esc)', soltar, 'c-mini c-x');
    cerrar.setAttribute('aria-label', 'Soltar la selección');
    const l = [...nodos].sort((a, b) => d.archivos[arch[b]].k - d.archivos[arch[a]].k), marca = h('i', {class: 'c-pt', 'aria-hidden': 'true'});
    rama[l[0]].getStyle && (marca.style.background = rama[l[0]].getStyle());
    ficha.replaceChildren(h('header', {}, marca, h('h3', {text: nombre}), cerrar), h('p', {class: 'c-meta', text: `${l.length.toLocaleString('es-CL')} nota(s) en la carpeta`}),
      h('ul', {class: 'c-vecinos'}, ...l.slice(0, 40).map(j => h('li', {}, h('button', {type: 'button', title: d.archivos[arch[j]].r, onclick: () => seleccionar(j)}, h('span', {text: d.archivos[arch[j]].t}), h('small', {text: `${d.archivos[arch[j]].k}`}))))));
  }
  /** El rayo de una lectura: nace fuera del cerebro, en línea con la estrella, y salta quebrado hasta ella. */
  function rayo(k) {
    const r = RAYOS.reduce((a, b) => (a.t0 < b.t0 ? a : b)), p = estrellas.geometry.attributes.position.array, c = estrellas.geometry.attributes.aColor.array;
    const x = p[3 * k], y = p[3 * k + 1], z = p[3 * k + 2], d = Math.hypot(x, y, z) || 1, a = r.l.geometry.attributes.position;
    for (let i = 0; i < 7; i++) {
      const f = i / 6, fuera = 150 * (1 - f), s = i === 0 || i === 6 ? 0 : 9 * (1 - f);
      a.setXYZ(i, x + x / d * fuera + (Math.random() - .5) * 2 * s, y + y / d * fuera + (Math.random() - .5) * 2 * s, z + z / d * fuera + (Math.random() - .5) * 2 * s);
    }
    a.needsUpdate = true; r.l.material.color.setRGB(Math.min(1, c[3 * k] + .35), Math.min(1, c[3 * k + 1] + .35), Math.min(1, c[3 * k + 2] + .35));
    r.chispas.material.color.copy(r.l.material.color); r.t0 = reloj; r.l.visible = r.chispas.visible = true; r.l.material.opacity = r.chispas.material.opacity = 1; estado.rayos = (estado.rayos ?? 0) + 1;
  }
  /** Destello suave al pasar por encima en el árbol (un archivo o las notas de una carpeta). */
  function destellar(abs) {
    if (!estrellas || !porRuta || ctx.reducir() || !grupo.visible) return;
    const uno = porRuta.get(claveRuta(abs)), nodos = uno !== undefined ? [uno] : notasBajo(abs).slice(0, 150);
    if (!nodos.length) return;
    const a = estrellas.geometry.attributes.aPulso;
    for (const i of nodos) { const k = indiceEst[i]; if (k >= 0) a.array[k] = Math.max(a.array[k], reloj - 1.1); }
    a.needsUpdate = true; estado.destellos = (estado.destellos ?? 0) + 1;
  }

  /** Revisión de la memoria: qué cambió, qué está más enlazado y qué conviene ordenar. */
  function fichaRevision() {
    const d = estado.datos, cerrar = btn('×', 'Cerrar (Esc)', soltar, 'c-mini c-x');
    cerrar.setAttribute('aria-label', 'Cerrar la revisión');
    const seccion = (titulo, ks, vacio) => [h('h4', {text: `${titulo} (${ks.length})`}), ks.length
      ? h('ul', {class: 'c-vecinos'}, ...ks.slice(0, 25).map(k => h('li', {}, h('button', {type: 'button', title: d.archivos[k].r, onclick: () => seleccionar(deNota[k])}, h('span', {text: d.archivos[k].t}), h('small', {text: nombreProy(proy[deNota[k]])})))))
      : h('p', {class: 'c-meta', text: vacio})];
    const todas = d.archivos.map((_, k) => k), porTitulo = new Map();
    for (const k of todas) { const t = d.archivos[k].t.trim().toLowerCase(); if (!porTitulo.has(t)) porTitulo.set(t, []); porTitulo.get(t).push(k); }
    ficha.replaceChildren(
      h('header', {}, h('h3', {text: 'Revisar la memoria'}), cerrar),
      ...(ctx.puedeEnlazar?.() ? seccionEnlazar() : []),
      ...seccion('Nuevas o cambiadas desde tu última visita', nuevas(), estado.visita ? 'Nada cambió.' : 'Aparecerán a partir de tu próxima visita.'),
      ...seccion('Más conectadas', todas.filter(k => d.archivos[k].k > 0).sort((x, y) => d.archivos[y].k - d.archivos[x].k).slice(0, 10), 'Ninguna tiene enlaces.'),
      ...seccion('Vacías', todas.filter(k => !d.archivos[k].p), 'Ninguna.'),
      ...seccion('Sin título propio', todas.filter(k => d.archivos[k].p && d.archivos[k].t === d.archivos[k].r.split('/').pop().replace(/\.md$/i, '')), 'Ninguna.'),
      ...seccion('Huérfanas con posibles enlaces', todas.filter(k => !d.archivos[k].k && posibles.has(deNota[k])).sort((x, y) => posibles.get(deNota[y]).length - posibles.get(deNota[x]).length), 'Ninguna.'),
      ...seccion('Títulos casi iguales (¿duplicados?)', casiIguales(), 'Ninguno.'),
      ...seccion('Títulos repetidos', [...porTitulo.values()].filter(v => v.length > 1).sort((x, y) => y.length - x.length).flat(), 'Ninguno.'));
  }

  // Solo vale la respuesta del último pedido: si cambias de pestaña o de alcance mientras carga, la anterior se descarta.
  let pedido = 0, abortar = null, pedidoGrafos = 0;
  async function cargar(forzar = false) {
    clearTimeout(tReintento);
    const ses = ctx.sesion(); if (!ses) return;
    if (!grupo.visible) { if (forzar) estado.sucio = true; return; } // con la vista oculta no se lee el disco
    abortar?.abort(); abortar = new AbortController();
    const yo = ++pedido, signal = abortar.signal;
    estado.cargando = true; info.textContent = estado.datos ? 'Actualizando…' : 'Cargando…';
    try {
      const url = ctx.url?.(ses) ?? `/api/sesiones/${ses}/constelacion/archivos?alcance=${qAlcance()}&terceros=${estado.terceros ? 1 : 0}&max=${estado.max}${estado.max && estado.fijas.size ? `&fijar=${encodeURIComponent([...estado.fijas].join('\n'))}` : ''}${forzar ? '&refrescar=1' : ''}`;
      const r = await fetch(url, {signal});
      if (!r.ok) throw new Error(await r.text());
      const texto = await r.text();
      if (yo !== pedido) return;
      const d = JSON.parse(texto);
      if (d.calentando) { info.textContent = 'Indexando la bóveda…'; if (grupo.visible) tReintento = setTimeout(cargar, 700); return; }
      estado.sucio = false;
      if (texto !== estado.texto) { estado.texto = texto; construir(d); }
      informar();
    } catch (e) {
      if (yo === pedido) info.textContent = `No se pudo cargar: ${String(e.message ?? e).slice(0, 80)}`;
    } finally { if (yo === pedido) estado.cargando = false; }
  }
  function informar() {
    const d = estado.datos; if (!d) return;
    info.textContent = d.archivos.length ? `${d.ocultas?.length ? `mostrando ${d.archivos.length.toLocaleString('es-CL')} de ${d.total.toLocaleString('es-CL')}` : d.archivos.length.toLocaleString('es-CL')} notas · ${d.proyectos.length} ${boveda ? 'proyectos' : 'ámbitos'} · ${(d.enlaces.length + (d.implicitos?.length ?? 0)).toLocaleString('es-CL')} enlaces (${(d.implicitos?.length ?? 0).toLocaleString('es-CL')} implícitos)` : d.sin_acceso?.length ? 'No se pudo leer la carpeta.' : boveda ? 'No hay archivos .md aquí.' : 'Aún no hay nada en la memoria.';
    // Lo que falta y por qué: sin permisos se muestra lo guardado; con el tope, cuánto quedó fuera de cada proyecto.
    const lineas = [], mas = (l, n) => l.length > n ? ` y ${l.length - n} más` : '';
    if (d.sin_acceso?.length) lineas.push(`⚠ Sin acceso a ${d.sin_acceso.slice(0, 2).map(r => r || 'la carpeta').join(', ')}${mas(d.sin_acceso, 2)}: se muestran las notas guardadas.`);
    if (d.recortados?.length) lineas.push(`⚠ Tope de notas: ${d.recortados.slice(0, 3).map(r => `${r.p} ${r.n.toLocaleString('es-CL')} de ${r.hay.toLocaleString('es-CL')}`).join(', ')}${mas(d.recortados, 3)}.`);
    else if (d.recortada) lineas.push('⚠ Bóveda recortada: hay carpetas demasiado hondas.');
    avisos.replaceChildren(...lineas.map(text => h('div', {text})));
  }

  /* ---------- construcción ---------- */
  const liberar = () => {
    for (const o of [estrellas, hubs, ...Object.values(capas)]) { if (!o) continue; grupo.remove(o); o.geometry.dispose(); o.material.dispose(); o.dispose?.(); }
    estrellas = hubs = null; capas = {}; porRuta = null; anim = null;
    impulsos.fijar([]);
    liberarGrafo();
  };
  const lineas = (nombre, posiciones, opacidad) => {
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.BufferAttribute(new Float32Array(posiciones), 3));
    g.setAttribute('color', new THREE.BufferAttribute(new Float32Array(posiciones.length), 3));
    const o = new THREE.LineSegments(g, new THREE.LineBasicMaterial({vertexColors: true, opacity: opacidad, ...mezcla(THREE)}));
    o.frustumCulled = false; capas[nombre] = o; grupo.add(o);
    return o;
  };
  const punto = i => [pos[3 * i], pos[3 * i + 1], pos[3 * i + 2]];
  /** Línea punteada de `a` a `b`: añade sus trocitos a `salida` y anota de qué nodo es cada uno. */
  const trazos = (a, b, paso, salida, de, nodo) => {
    const largo = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]), n = Math.max(2, Math.min(14, Math.round(largo / (paso * .5 || 8))));
    for (let k = 0; k < n; k++) {
      for (const t of [k / n, (k + .45) / n]) salida.push(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t);
      de?.push(nodo);
    }
  };
  /** Arco entre dos puntos abombado hacia fuera del cerebro, en `n` tramos. */
  const arco = (a, b, n, alza, salida) => {
    const m = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2 + alza, (a[2] + b[2]) / 2];
    const p = t => [0, 1, 2].map(k => (1 - t) ** 2 * a[k] + 2 * (1 - t) * t * m[k] + t ** 2 * b[k]);
    for (let i = 0; i < n; i++) salida.push(...p(i / n), ...p((i + 1) / n));
  };

  function construir(d) {
    const selRuta = estado.sel >= 0 && estado.datos && arch[estado.sel] >= 0 ? claveRuta(rutaAbs(arch[estado.sel])) : null;
    // Si ya había una nube a la vista, cada nota se desliza desde donde estaba (en «Reducido», salta).
    const antes = estrellas && grupo.visible && !ctx.reducir() ? new Map([...porRuta].map(([r, i]) => [r, punto(i)])) : null;
    liberar();
    for (const a of d.archivos) if (!a.m && a.cuando) a.m = Date.parse(a.cuando.length > 10 ? a.cuando.replace(' ', 'T') : `${a.cuando}T00:00`) / 1000 || 0;
    estado.datos = d; N = d.nodos.length;
    pos = new Float32Array(N * 3); tipo = new Int8Array(N); proy = new Int32Array(N); padre = new Int32Array(N); arch = new Int32Array(N);
    deNota = new Int32Array(d.archivos.length); vecinos = Array.from({length: N}, () => null); hijos = Array.from({length: N}, () => []);
    let maxR = 120;
    d.nodos.forEach((n, i) => {
      pos.set(n.slice(0, 3), 3 * i); tipo[i] = n[3]; proy[i] = n[4]; padre[i] = n[5]; arch[i] = n[6];
      if (n[6] >= 0) deNota[n[6]] = i;
      if (n[5] >= 0) hijos[n[5]].push(i);
      maxR = Math.max(maxR, Math.hypot(n[0], n[1], n[2]));
    });
    radioNube = maxR;
    for (const [a, b] of d.enlaces) { (vecinos[a] ??= new Set()).add(b); (vecinos[b] ??= new Set()).add(a); }
    posibles = new Map();
    for (const [a, b, t] of d.implicitos ?? []) for (const [x, y] of [[a, b], [b, a]]) { if (!posibles.has(x)) posibles.set(x, []); posibles.get(x).push([y, t]); }
    porRuta = new Map(); d.archivos.forEach((_, k) => porRuta.set(claveRuta(rutaAbs(k)), deNota[k]));
    ocultas = new Set((d.ocultas ?? []).map(o => claveRuta(absDe(o.r))));
    colores = d.proyectos.map(p => new THREE.Color(paleta[p.hue % paleta.length]));
    // Cada subcarpeta con su tono (notas, hub de carpeta y ramas del árbol); el hub del proyecto conserva el suyo.
    rama = Array.from({length: N}, (_, i) => colores[proy[i]]);
    const tonos = new Map();
    d.archivos.forEach((a, k) => {
      const partes = a.r.split('/');
      if (partes.length < 3) return;
      const clave = `${partes[0]}/${partes[1]}`, i = deNota[k];
      if (!tonos.has(clave)) tonos.set(clave, tonoRama(THREE, colores[proy[i]], clave));
      for (let x = i; x >= 0 && tipo[x] !== NIVEL.hub; x = padre[x]) rama[x] = tonos.get(clave);
    });

    // estrellas (notas)
    // Detrás de las notas, en el mismo objeto (ni una llamada de dibujo más), la «piel»: puntos tenues que dibujan la silueta.
    const nNotas = d.archivos.length, nPiel = nNotas ? d.piel.length / 3 : 0, total = nNotas + nPiel;
    const p = new Float32Array(total * 3), c = new Float32Array(total * 3), tam = new Float32Array(total), pul = new Float32Array(total).fill(-100), aluz = new Float32Array(total), rgb = {};
    // El tamaño sigue a la separación entre notas: pocas se ven grandes, miles se achican sin desaparecer.
    const base = Math.max(5.5, Math.min(19, d.paso * .42));
    p.set(d.piel.slice(0, nPiel * 3), nNotas * 3);
    for (let k = nNotas; k < total; k++) { c.set(ctx.piel ?? [.5, .66, .8], 3 * k); tam[k] = 3.6; aluz[k] = .5; pul[k] = -1000; }
    alfas = new Float32Array(nNotas); luzDe = new Float32Array(nNotas); escalaEst = new Float32Array(nNotas); indiceEst = new Int32Array(N).fill(-1);
    for (let k = 0; k < nNotas; k++) {
      const i = deNota[k], a = d.archivos[k];
      indiceEst[i] = k; p.set(punto(i), 3 * k);
      rama[i].getRGB(rgb, THREE.SRGBColorSpace); c.set([rgb.r, rgb.g, rgb.b], 3 * k);
      // Las de la corteza, algo más grandes y brillantes; las enlazadas y largas, un poco más; y una variación propia de cada
      // ruta para que no parezca una rejilla. Con muchas notas, menos luz: si no, la suma las quema a blanco y se pierde el color.
      const v = hash(a.r), denso = nNotas > 800 ? Math.max(.6, Math.sqrt(800 / nNotas)) : 1;
      escalaEst[k] = tam[k] = base * (1 + Math.min(.7, Math.log2(1 + a.k) * .18) + Math.min(.2, Math.log10(1 + a.p / 200) * .16)) * (a.s ? 1.12 : .9) * (.74 + .52 * (v & 255) / 255) * (.4 + .6 * Math.sqrt(denso));
      alfas[k] = luzDe[k] = aluz[k] = (a.s ? .86 : .5) * (.78 + .44 * ((v >>> 8) & 255) / 255) * (.25 + .75 * denso);
      // Estrella nueva (v27): la nota de las últimas 24 h brilla más; si nace con la vista abierta, lo hace con un estallido.
      if (a.m * 1000 > Date.now() - 864e5) { alfas[k] = luzDe[k] = aluz[k] = Math.min(1.5, aluz[k] * 1.45); escalaEst[k] = tam[k] *= 1.2; }
      if (antes && !antes.has(claveRuta(rutaAbs(k)))) pul[k] = reloj;
    }
    const g = new THREE.BufferGeometry();
    for (const [nombre, datos, n] of [['position', p, 3], ['aColor', c, 3], ['aSize', tam, 1], ['aAlpha', aluz, 1], ['aPulso', pul, 1]]) g.setAttribute(nombre, new THREE.BufferAttribute(datos, n));
    estrellas = new THREE.Points(g, materialEstrellas(THREE, renderer.getPixelRatio(), reloj, cal.halo));
    estrellas.frustumCulled = false; estrellas.name = 'estrellas'; grupo.add(estrellas);

    // hubs (proyectos y carpetas)
    hubDe = [];
    for (let i = 0; i < N; i++) if (tipo[i] !== NIVEL.nota) hubDe.push(i);
    hubs = new THREE.InstancedMesh(new THREE.IcosahedronGeometry(1, 1), new THREE.MeshBasicMaterial({transparent: true, opacity: .75}), Math.max(1, hubDe.length));
    const m = new THREE.Matrix4();
    hubDe.forEach((i, k) => {
      const r = tipo[i] === NIVEL.hub ? 2 + Math.log10(1 + d.proyectos[proy[i]].c) * 1.4 : 1.2;
      m.makeScale(r, r, r).setPosition(...punto(i)); hubs.setMatrixAt(k, m); hubs.setColorAt(k, rama[i]);
    });
    hubs.count = hubDe.length; hubs.frustumCulled = false; grupo.add(hubs);

    // líneas: árbol, fibras entre proyectos, enlaces de mayor peso y etiquetas compartidas
    const arbol = []; for (const [a, b] of d.arbol) arbol.push(...punto(a), ...punto(b));
    hubProy = []; for (const i of hubDe) if (tipo[i] === NIVEL.hub) hubProy[proy[i]] = i;
    const fibras = []; for (const [a, b] of d.calloso) if (hubProy[a] !== undefined && hubProy[b] !== undefined) arco(punto(hubProy[a]), punto(hubProy[b]), cal.arcos, 28, fibras);
    const peso = ([a, b]) => d.archivos[arch[a]].k + d.archivos[arch[b]].k;
    const macro = d.enlaces.filter(([a, b]) => proy[a] === proy[b]).sort((x, y) => peso(y) - peso(x)).slice(0, MAX_ENLACES_MACRO);
    const enl = []; for (const [a, b] of macro) enl.push(...punto(a), ...punto(b));
    const tg = [], tgDe = [];
    for (const [, nodos] of d.tags) {
      const cen = [0, 1, 2].map(k => nodos.reduce((s, i) => s + pos[3 * i + k], 0) / nodos.length * .8);
      for (const i of nodos) { tg.push(...cen, ...punto(i)); tgDe.push(i); }
    }
    // Menciones: punteadas (trocitos de línea con hueco), así no hace falta otro material ni otra llamada de dibujo.
    const pun = [], punDe = [];
    for (const [a, b] of (d.implicitos ?? []).slice(0, MAX_IMPLICITOS)) trazos(punto(a), punto(b), d.paso, pun, punDe, [a, b]);
    // Las capas van en UN objeto (una llamada de dibujo): cada una es un tramo, su opacidad va dentro del color y
    // apagarla es pintarla de negro (con mezcla aditiva el negro no suma).
    const partes = {arbol: [arbol, d.archivos.length > 1500 ? .065 : .12], calloso: [fibras, .5], enlaces: [enl, d.archivos.length > 1500 ? .13 : .22], menciones: [pun, d.archivos.length > 1500 ? .075 : .3], tags: [tg, .16]};
    const puntosRed = new Float32Array(Object.values(partes).reduce((s, [v]) => s + v.length, 0)), rangos = {};
    let desde = 0;
    for (const [nombre, [v, opacidad]] of Object.entries(partes)) { puntosRed.set(v, desde); rangos[nombre] = {desde: desde / 3, n: v.length / 3, opacidad}; desde += v.length; }
    lineas('red', puntosRed, 1).userData = {rangos, pares: {arbol: d.arbol, enlaces: macro, calloso: d.calloso}, tags: tgDe, punDe, tramos: cal.arcos};
    lineas('foco', [], .9).visible = false;
    // Las chispas viajan solo por aristas que se dibujan.
    const arista = (a, b, capa, curva = null) => ({a, b, A: punto(a), B: punto(b), M: curva, color: rama[capa === 'arbol' ? b : a], capa});
    impulsos.fijar([
      ...d.arbol.map(([a, b]) => arista(a, b, 'arbol')),
      ...macro.map(([a, b]) => arista(a, b, 'enlaces')),
      ...d.calloso.filter(([a, b]) => hubProy[a] !== undefined && hubProy[b] !== undefined).map(([a, b]) => {
        const x = hubProy[a], y = hubProy[b], A = punto(x), B = punto(y);
        return arista(x, y, 'calloso', [(A[0] + B[0]) / 2, (A[1] + B[1]) / 2 + 28, (A[2] + B[2]) / 2]);
      }),
    ]);

    estado.sel = selRuta && porRuta.has(selRuta) ? porRuta.get(selRuta) : -1;
    estado.aislado = -1; estado.sobre = -1; estado.gsel = -1; estado.detalle = null;
    cargarGrafos();
    if (estado.busqueda) buscar(estado.busqueda, false);
    pintar(); mostrarFicha();
    if (antes) animarDesde(antes);
    if (d.archivos.length && !encuadrado && grupo.visible && M.sector === SECTOR) { encuadrado = true; encuadrar(); }
    estado.desde = -1; estado.ruta = null;
    if (estado.visita === null && M.sector === SECTOR && grupo.visible) abrirVisita();
    if (filtrando()) filtrar();
  }
  function abrirVisita() { estado.visita = Number(localStorage.getItem(claveVisita())) || 0; destellarNuevas(); }
  function animarDesde(antes) {
    const a = estrellas.geometry.attributes.position, hasta = a.array.slice(0, estado.datos.archivos.length * 3), desde = hasta.slice();
    let movidas = 0;
    estado.datos.archivos.forEach((_, k) => { const v = antes.get(claveRuta(rutaAbs(k))); if (v && Math.hypot(v[0] - hasta[3 * k], v[1] - hasta[3 * k + 1], v[2] - hasta[3 * k + 2]) > .5) { desde.set(v, 3 * k); movidas++; } });
    if (!movidas) return;
    estado.animaciones = (estado.animaciones ?? 0) + 1;
    const lineas = [...Object.values(capas), hubs].map(o => [o.material, o.material.opacity]);
    anim = {t0: performance.now(), desde, hasta, lineas};
    a.array.set(desde); a.needsUpdate = true;
    for (const [m] of lineas) m.opacity = 0;
  }
  /** 600 ms: las estrellas viajan y las líneas y los hubs (ya en su sitio final) aparecen. */
  function avanzarAnim() {
    const u = Math.min(1, (performance.now() - anim.t0) / 600), e = u * u * (3 - 2 * u), a = estrellas.geometry.attributes.position;
    for (let v = 0; v < anim.hasta.length; v++) a.array[v] = anim.desde[v] + (anim.hasta[v] - anim.desde[v]) * e;
    a.needsUpdate = true;
    for (const [m, o] of anim.lineas) m.opacity = o * e;
    if (u === 1) anim = null;
  }

  /* ---------- Graphify: nivel 0 (anillo y comunidades sobre cada lóbulo) y nivel 1 (detalle de un grafo) ---------- */
  async function cargarGrafos() {
    const ses = ctx.sesion(); if (!ses || !boveda) return;
    const yo = ++pedidoGrafos;
    try {
      const r = await fetch(`/api/sesiones/${ses}/constelacion/graphify?alcance=${qAlcance()}`);
      if (!r.ok) return;
      const grafos = (await r.json()).grafos ?? [];
      if (yo !== pedidoGrafos) return;
      estado.grafos = grafos;
      pintarGrafo(); if (estado.sel >= 0) mostrarFicha();
    } catch { if (yo === pedidoGrafos) estado.grafos = []; }
  }
  const grafosDe = nombre => estado.grafos.filter(g => g.proyecto === nombre);
  function liberarGrafo() {
    for (const k of ['puntos', 'lineas']) { const o = grafo[k]; if (!o) continue; grupo.remove(o); o.geometry.dispose(); o.material.dispose(); grafo[k] = null; }
    grafo.items = [];
  }
  /** Un punto del lóbulo del proyecto: centro del hub, normal hacia fuera y dos tangentes. */
  function marco(p) {
    // El centro del proyecto está dentro del volumen: se proyecta a la superficie para que el anillo quede fuera, a la vista.
    const lado = estado.datos.proyectos[p].lado, c = new THREE.Vector3(lado * 66, 0, 0), d = new THREE.Vector3(...punto(hubProy[p])).sub(c);
    if (d.lengthSq() < 1) d.set(lado, 0, 0);
    const h0 = d.clone().multiplyScalar(1 / Math.hypot(d.x / 100, d.y / 128, d.z / 215)).add(c), n = d.normalize();
    const e1 = new THREE.Vector3(0, 1, 0).cross(n).normalize(); if (!e1.lengthSq()) e1.set(1, 0, 0);
    return {h0, n, e1, e2: n.clone().cross(e1)};
  }
  const en = (m, alto, radio, ang) => m.h0.clone().addScaledVector(m.n, alto).addScaledVector(m.e1, Math.cos(ang) * radio).addScaledVector(m.e2, Math.sin(ang) * radio);
  function pintarGrafo() {
    liberarGrafo();
    const d = estado.datos; if (!d || !estado.grafos.length) return;
    const p = [], c = [], lp = [], lc = [], tam = [], items = [], rgb = {};
    const color = new THREE.Color('#4CC9B0'), claro = new THREE.Color('#EAE6DF');
    const linea = (a, b, col, f) => { lp.push(a.x, a.y, a.z, b.x, b.y, b.z); for (let k = 0; k < 2; k++) lc.push(col.r * f, col.g * f, col.b * f); };
    const poner = (v, col, t, item) => { p.push(v.x, v.y, v.z); col.getRGB(rgb, THREE.SRGBColorSpace); c.push(rgb.r, rgb.g, rgb.b); tam.push(t); items.push({...item, v}); };
    const usados = new Map(); // un proyecto con dos grafos: anillos concéntricos
    for (const g of estado.grafos) {
      const pi = d.proyectos.findIndex(x => x.n === g.proyecto); if (pi < 0 || hubProy[pi] === undefined) continue;
      const m = marco(pi), orden = usados.get(pi) ?? 0; usados.set(pi, orden + 1);
      const R = 15 + orden * 11 + Math.min(14, Math.log10(1 + g.resumen.nodos) * 3);
      for (let k = 0; k < 48; k++) linea(en(m, 9, R, k / 48 * 6.2832), en(m, 9, R, (k + 1) / 48 * 6.2832), color, .55);
      if (estado.detalle?.carpeta === g.carpeta) continue;
      const pts = g.resumen.top.map((_, k) => en(m, 9, R, k / g.resumen.top.length * 6.2832));
      g.resumen.top.forEach((com, k) => { poner(pts[k], color, 6 + Math.min(8, Math.sqrt(com.n) * .45), {clase: 'comunidad', g, com}); linea(m.h0, pts[k], color, .1); });
      for (const [a, b, n] of g.resumen.enlaces) linea(pts[a], pts[b], color, Math.min(.5, .08 + Math.log2(1 + n) * .05));
    }
    const det = estado.detalle, pi = det ? d.proyectos.findIndex(x => x.n === det.proyecto) : -1;
    if (det && pi >= 0 && hubProy[pi] !== undefined) {
      const m = marco(pi), n = det.detalle.comunidades.length;
      const centros = det.detalle.comunidades.map((_, k) => en(m, 46, 9 + 66 * Math.sqrt((k + .5) / n), k * 2.399963));
      det.detalle.comunidades.forEach((com, k) => { poner(centros[k], color, 6 + Math.min(9, Math.sqrt(com.n) * .5), {clase: 'comunidad', g: det, com}); if (k < 20) linea(m.h0, centros[k], color, .07); });
      const vistos = {}, nodos = det.detalle.nodos.map(nodo => {
        const k = vistos[nodo.comunidad] = (vistos[nodo.comunidad] ?? 0) + 1;
        const v = centros[nodo.comunidad].clone().addScaledVector(m.e1, Math.cos(k * 2.4) * (3 + k * .5)).addScaledVector(m.e2, Math.sin(k * 2.4) * (3 + k * .5)).addScaledVector(m.n, 3);
        poner(v, claro, 5 + Math.min(4, Math.log2(1 + nodo.grado)), {clase: 'nodo', g: det, nodo});
        linea(centros[nodo.comunidad], v, color, .2);
        return v;
      });
      for (const [a, b] of det.detalle.enlaces) linea(nodos[a], nodos[b], claro, .12);
    }
    if (!lp.length) return;
    const gp = new THREE.BufferGeometry();
    for (const [nombre, datos, n] of [['position', p, 3], ['aColor', c, 3], ['aSize', tam, 1], ['aAlpha', tam.map(() => .85), 1], ['aPulso', tam.map(() => -100), 1]]) gp.setAttribute(nombre, new THREE.BufferAttribute(new Float32Array(datos), n));
    grafo.puntos = new THREE.Points(gp, materialEstrellas(THREE, renderer.getPixelRatio(), reloj, cal.halo));
    const gl = new THREE.BufferGeometry();
    gl.setAttribute('position', new THREE.BufferAttribute(new Float32Array(lp), 3)); gl.setAttribute('color', new THREE.BufferAttribute(new Float32Array(lc), 3));
    grafo.lineas = new THREE.LineSegments(gl, new THREE.LineBasicMaterial({vertexColors: true, opacity: .9, ...mezcla(THREE)}));
    for (const o of [grafo.puntos, grafo.lineas]) { o.frustumCulled = false; o.visible = estado.capas.graphify; grupo.add(o); }
    grafo.items = items;
  }
  async function explorarGrafo(g) {
    info.textContent = 'Abriendo el grafo…';
    try {
      const r = await fetch(`/api/sesiones/${ctx.sesion()}/constelacion/graphify?alcance=${qAlcance()}&grafo=${encodeURIComponent(g.carpeta)}`);
      if (!r.ok) throw new Error(await r.text());
      estado.detalle = await r.json(); estado.gsel = -1;
      if (!estado.capas.graphify) hud.querySelector('[title^="Comunidades de los grafos"]').click();
      pintarGrafo(); mostrarFicha();
      const pi = estado.datos.proyectos.findIndex(x => x.n === g.proyecto);
      const m = marco(pi); volar(m.h0.addScaledVector(m.n, 40).add(centro), 300); // al detalle, que flota sobre la superficie
    } catch (e) { info.textContent = `Grafo: ${String(e.message ?? e).slice(0, 80)}`; return; }
    informar();
  }
  const ocultarDetalle = () => { estado.detalle = null; estado.gsel = -1; pintarGrafo(); mostrarFicha(); };
  const botonesGrafo = nombre => grafosDe(nombre).flatMap(g => {
    const sufijo = grafosDe(nombre).length > 1 ? ` (${g.carpeta.split('/').pop()})` : '';
    return [estado.detalle?.carpeta === g.carpeta ? btn('Ocultar detalle' + sufijo, 'Volver al resumen del grafo', ocultarDetalle) : btn('Explorar Graphify' + sufijo, `${g.resumen.nodos.toLocaleString('es-CL')} nodos · ${g.resumen.comunidades} comunidades`, () => explorarGrafo(g)),
      ...(g.informe ? [h('a', {class: 'c-enlace', href: '#', title: 'GRAPH_REPORT.md', text: 'Informe del grafo' + sufijo, onclick: e => { e.preventDefault(); ctx.leer(g.informe, 'GRAPH_REPORT.md'); }})] : [])];
  });
  /** Los archivos de un tema de Graphify (del detalle del grafo; se pide la primera vez). */
  function listaDelTema(it) {
    if (!it.com.fuentes) {
      it.com.fuentes = [];
      fetch(`/api/sesiones/${ctx.sesion()}/constelacion/graphify?alcance=${qAlcance()}&grafo=${encodeURIComponent(it.g.carpeta)}`)
        .then(r => r.ok ? r.json() : null)
        .then(d => { const c = d?.detalle.comunidades.find(x => x.nombre === it.com.nombre); if (!c) return; it.com.fuentes = c.fuentes ?? []; if (grafo.items[estado.gsel] === it) mostrarFicha(); })
        .catch(() => {});
    }
    if (!it.com.fuentes.length) return [];
    const abrir = f => { const abs = `${it.g.base}\\${f.replace(/\//g, '\\')}`; if (porRuta?.has(claveRuta(abs))) { estado.gsel = -1; api.enfocarRuta(abs); } else ctx.leer(abs, f.split('/').pop()); };
    return [h('h4', {text: `Archivos del tema (${it.com.fuentes.length})`}), h('ul', {class: 'c-vecinos c-tema'}, ...it.com.fuentes.map(f => h('li', {}, h('button', {type: 'button', title: f, onclick: () => abrir(f)}, h('span', {text: f.split('/').pop()}), h('small', {text: f.split('/').slice(-2, -1)[0] ?? ''})))))];
  }
  function elegirTema(k) { estado.gsel = k; estado.sel = -1; estado.revisar = false; pintar(); mostrarFicha(); }
  function fichaGrafo() {
    const it = grafo.items[estado.gsel], cerrar = btn('×', 'Soltar (Esc)', soltar, 'c-mini c-x');
    cerrar.setAttribute('aria-label', 'Soltar la selección');
    const marca = h('i', {class: 'c-pt', 'aria-hidden': 'true'}); marca.style.background = '#4CC9B0';
    const fuente = it.nodo?.fuente ? `${it.g.base}\\${it.nodo.fuente.replace(/\//g, '\\')}` : null;
    ficha.replaceChildren(
      h('header', {}, marca, h('h3', {text: it.com?.nombre ?? it.nodo.nombre}), cerrar),
      h('p', {class: 'c-meta', text: it.com ? `Comunidad de Graphify · ${it.g.proyecto} · ${it.com.n} nodos · ${it.com.grado} enlaces hacia otras` : `${it.nodo.tipo} · Graphify de ${it.g.proyecto} · ${it.nodo.grado} conexiones`}),
      ...(it.com?.dioses.length ? [h('p', {class: 'c-extracto', text: 'Lo más conectado: ' + it.com.dioses.join(' · ')})] : []),
      ...(it.nodo?.fuente ? [h('p', {class: 'c-ruta', text: it.nodo.fuente})] : []),
      ...(it.com ? listaDelTema(it) : []),
      h('div', {class: 'c-acciones'},
        ...(fuente && /\.(md|txt)$/i.test(fuente) ? [btn('Leer la fuente', fuente, () => { if (!api.enfocarRuta(fuente)) estado.gsel = -1; ctx.leer(fuente, fuente.split('\\').pop()); }, 'c-pri')] : []),
        ...(fuente ? [btn('Adjuntar al Director', 'Poner la ruta en el chat', () => ctx.adjuntar(fuente))] : []),
        ...botonesGrafo(it.g.proyecto)));
  }
  /** Punto de Graphify bajo el cursor (y a cuántos píxeles). */
  function picarGrafo(x, y) {
    if (!grafo.puntos?.visible) return {k: -1, d: Infinity};
    const e = matriz(), W = renderer.domElement.clientWidth, H = renderer.domElement.clientHeight;
    let k = -1, mejor = RADIO_PICK;
    grafo.items.forEach((it, j) => {
      const {x: px, y: py, z: pz} = it.v, w = e[3] * px + e[7] * py + e[11] * pz + e[15];
      if (w <= 0) return;
      const d = Math.hypot(((e[0] * px + e[4] * py + e[8] * pz + e[12]) / w * .5 + .5) * W - x, (.5 - (e[1] * px + e[5] * py + e[9] * pz + e[13]) / w * .5) * H - y);
      if (d < mejor) { mejor = d; k = j; }
    });
    return {k, d: mejor};
  }
  /* ---------- Obsidian (o el programa por defecto) ---------- */
  const enBoveda = ruta => (estado.datos?.obsidian ?? []).some(b => claveRuta(ruta).startsWith(claveRuta(b) + '\\'));
  function botonObsidian(ruta, clase = 'c-btn') {
    const texto = !estado.datos ? 'Abrir fuera de Lince' : enBoveda(ruta) ? 'Abrir en Obsidian' : 'Abrir con el programa';
    return h('button', {type: 'button', class: clase, title: 'Solo funciona en este PC', text: texto, onclick: async ev => {
      const b = ev.currentTarget, r = await fetch('/api/constelacion/obsidian', {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({ruta})});
      if (!r.ok) { b.textContent = 'No se pudo abrir'; b.title = await r.text(); }
    }});
  }

  /* ---------- atenuaciones y colores ---------- */  /** Cuánto brilla cada nodo según la selección, la búsqueda y el lóbulo aislado (0..1). */
  const brillo = i => {
    if (estado.aislado >= 0 && proy[i] !== estado.aislado) return .05;
    if (estado.busqueda) return indiceEst[i] >= 0 && estado.aciertos.includes(i) ? 1 : .08;
    const s = estado.sel;
    if (s < 0) return 1;
    if (i === s || vecinos[s]?.has(i)) return 1;
    if (tipo[s] !== NIVEL.nota && proy[i] === proy[s]) return 1;
    return .15;
  };
  function pintar() {
    if (!estrellas) return;
    const enAcierto = estado.busqueda ? new Set(estado.aciertos) : null;
    const b = enAcierto ? i => (estado.aislado >= 0 && proy[i] !== estado.aislado ? .05 : enAcierto.has(i) ? 1 : .08) : brillo;
    const al = estrellas.geometry.attributes.aAlpha, sz = estrellas.geometry.attributes.aSize, camino = estado.ruta && new Set(estado.ruta);
    for (let k = 0; k < deNota.length; k++) {
      const i = deNota[k], v = b(i);
      const cumple = !filtrando() || pasa(k), enRuta = camino?.has(i);
      al.array[k] = estado.carpeta ? (estado.carpeta.nodos.has(i) ? .95 : luzDe[k] * .1) : camino ? (enRuta ? 1 : luzDe[k] * .12) : cumple && filtrando() ? Math.max(.9, v) : (v >= 1 && (estado.sel >= 0 || enAcierto) ? .92 : luzDe[k]) * v * (cumple ? 1 : .07);
      sz.array[k] = escalaEst[k] * (i === estado.sel ? 1.9 : enRuta || enAcierto?.has(i) || (filtrando() && cumple) ? 1.4 : 1);
    }
    al.needsUpdate = sz.needsUpdate = true;
    const col = new THREE.Color();
    hubDe.forEach((i, k) => { col.copy(rama[i]).multiplyScalar(Math.max(.12, estado.aislado >= 0 && proy[i] !== estado.aislado ? .1 : estado.sel >= 0 && proy[i] !== proy[estado.sel] ? .25 : 1)); hubs.setColorAt(k, col); });
    if (hubs.instanceColor) hubs.instanceColor.needsUpdate = true;
    const tenue = estado.sel >= 0 || enAcierto ? .25 : 1;
    const red = capas.red, tinta = red.geometry.attributes.color, {rangos, pares: redPares} = red.userData;
    const pintarCapa = (nombre, de) => {
      const {desde, n, opacidad} = rangos[nombre], ver = nombre === 'calloso' || estado.capas[nombre];
      for (let v = 0; v < n; v++) {
        if (!ver) { tinta.setXYZ(desde + v, 0, 0, 0); continue; }
        const [c, f] = de(v); tinta.setXYZ(desde + v, c.r * f * opacidad, c.g * f * opacidad, c.b * f * opacidad);
      }
      tinta.needsUpdate = true;
    };
    const filtro = i => estado.aislado >= 0 && proy[i] !== estado.aislado ? .05 : tenue;
    // Las líneas largas se atenúan y las del árbol se desvanecen hacia el hub: si no, mil líneas juntas lo queman a blanco.
    const corta = ([a, b]) => Math.max(.12, Math.min(1, estado.datos.paso * 3.5 / (Math.hypot(...punto(a).map((x, k) => x - pos[3 * b + k])) || 1)));
    pintarCapa('arbol', v => { const par = redPares.arbol[v >> 1], i = par[v & 1]; return [rama[i], filtro(i) * corta(par) * Math.max(.06, Math.min(1, 40 / hijos[par[0]].length)) * (v & 1 ? 1 : .06)]; });
    const grado = i => Math.min(1, 6 / (vecinos[i]?.size || 1)); // una nota índice con 500 enlaces no debe encandilar
    pintarCapa('enlaces', v => { const par = redPares.enlaces[v >> 1], i = par[v & 1]; return [colores[proy[i]], filtro(i) * corta(par) * Math.max(.05, grado(par[0]) * grado(par[1]))]; });
    pintarCapa('tags', v => { const i = red.userData.tags[v >> 1]; return [colores[proy[i]], filtro(i)]; });
    const niebla = new THREE.Color('#7F97A8');
    pintarCapa('menciones', v => { const par = red.userData.punDe[v >> 1]; return [niebla, filtro(par[v & 1]) * corta(par)]; });
    const pares = redPares.calloso, porArco = red.userData.tramos * 2;
    pintarCapa('calloso', v => {
      const [a, bb, n] = pares[Math.floor(v / porArco)], f = Math.min(1, .25 + Math.log2(1 + n) * .14);
      const t = (v % porArco) / porArco;
      return [t < .5 ? colores[a] : colores[bb], f * (estado.aislado >= 0 && a !== estado.aislado && bb !== estado.aislado ? .05 : tenue)];
    });
    pintarFoco();
  }
  /** Enlaces exactos (y la rama) de la nota seleccionada o bajo el cursor. */
  function pintarFoco() {
    if (!capas.foco) return;
    const i = estado.sobre >= 0 ? estado.sobre : estado.sel, p = [], c = [];
    const ambar = new THREE.Color('#E59A38'), cian = new THREE.Color('#4CC9B0');
    const poner = (a, b, color, curvo) => {
      const antes = p.length;
      if (curvo) arco(punto(a), punto(b), Math.round(cal.arcos * .78), 18, p); else p.push(...punto(a), ...punto(b));
      for (let k = antes; k < p.length; k += 3) c.push(color.r, color.g, color.b);
    };
    if (estado.ruta) for (let k = 1; k < estado.ruta.length; k++) poner(estado.ruta[k - 1], estado.ruta[k], ambar, true);
    else if (i >= 0) {
      for (let a = i; padre[a] >= 0; a = padre[a]) poner(a, padre[a], rama[i], false);
      if (tipo[i] !== NIVEL.nota) for (const hijo of hijos[i]) poner(i, hijo, rama[hijo], false);
      const salientes = new Set(estado.datos.enlaces.filter(([a]) => a === i).map(([, b]) => b));
      for (const v of vecinos[i] ?? []) poner(i, v, salientes.has(v) ? ambar : cian, proy[v] !== proy[i]);
      const niebla = new THREE.Color('#9FB4C4');
      for (const [v] of (posibles.get(i) ?? []).slice(0, 40)) { const antes = p.length; trazos(punto(i), punto(v), estado.datos.paso, p); for (let k = antes; k < p.length; k += 3) c.push(niebla.r, niebla.g, niebla.b); }
    }
    const g = capas.foco.geometry;
    g.setAttribute('position', new THREE.BufferAttribute(new Float32Array(p), 3));
    g.setAttribute('color', new THREE.BufferAttribute(new Float32Array(c), 3));
    capas.foco.visible = p.length > 0; // sin nada que resaltar no gasta una llamada de dibujo
  }

  /* ---------- cámara dentro del sector ---------- */
  function volar(destino, distancia, dur = .7) {
    // Se mira desde FUERA del cerebro (la normal de la corteza): el lóbulo queda de cara, no de canto.
    const dir = destino.clone().sub(centro).normalize().add(new THREE.Vector3(0, .12, .25)).normalize();
    const hasta = destino.clone().addScaledVector(dir, distancia);
    if (ctx.reducir()) { camera.position.copy(hasta); controls.target.copy(destino); vuelo = null; return; }
    vuelo = {t0: reloj, dur, desde: {pos: camera.position.clone(), tgt: controls.target.clone()}, hasta: {pos: hasta, tgt: destino.clone()}};
  }
  /** Distancia para que toda la nube quepa en el lienzo, y esa vista como posición por defecto del sector. */
  function distanciaTotal() {
    const v = camera.fov * Math.PI / 360, asp = camera.aspect || 1;
    return Math.min(2200, radioNube * 1.14 / Math.sin(Math.atan(Math.tan(v) * Math.min(1, asp))));
  }
  /** Vista por defecto: desde arriba y un poco hacia atrás (el frente queda arriba): se ven los dos hemisferios y la fisura. */
  const vista = d => [sitio[0], sitio[1] + d * .85, sitio[2] - d * .53];
  function encuadrar() {
    const d = distanciaTotal();
    M.SECTORES[SECTOR].pos = vista(d);
    const destino = centro.clone(), hasta = new THREE.Vector3(...M.SECTORES[SECTOR].pos);
    if (ctx.reducir()) { camera.position.copy(hasta); controls.target.copy(destino); return; }
    if (M.retocarVuelo?.(SECTOR, hasta, destino)) return; // el viaje hacia aquí aún va empezando: aterriza ya encuadrado
    vuelo = {t0: reloj, dur: .8, desde: {pos: camera.position.clone(), tgt: controls.target.clone()}, hasta: {pos: hasta, tgt: destino}};
  }
  const mundo = i => new THREE.Vector3(pos[3 * i], pos[3 * i + 1], pos[3 * i + 2]).add(centro);

  /* ---------- selección y ficha ---------- */
  function seleccionar(i, {volarA = true} = {}) {
    if (i < 0 || i >= N) return;
    // «Ruta hasta…»: esta es la nota de destino.
    estado.ruta = null; estado.carpeta = null;
    if (estado.desde >= 0 && estado.desde !== i && tipo[i] === NIVEL.nota) {
      const camino = caminoEntre(estado.desde, i);
      estado.ruta = camino; estado.desde = -1;
      filtrado.textContent = camino ? `Camino de ${camino.length - 1} enlace(s).` : 'No hay un camino de enlaces entre esas dos notas.';
    }
    estado.revisar = false; estado.sel = i; estado.sobre = -1; estado.gsel = -1;
    if (estado.busqueda) { estado.busqueda = ''; estado.aciertos = []; estado.acierto = -1; campo.value = ''; cuenta.textContent = ''; } // elegir una nota cierra la búsqueda
    pintar(); mostrarFicha();
    if (volarA) volar(mundo(i), tipo[i] === NIVEL.nota ? 130 : tipo[i] === NIVEL.carpeta ? 190 : Math.min(460, 170 + Math.sqrt(estado.datos.proyectos[proy[i]].c) * 8));
  }
  function soltar() {
    if (estado.sel < 0 && estado.aislado < 0 && estado.gsel < 0 && !estado.revisar && !estado.ruta && estado.desde < 0 && !estado.carpeta) return false;
    estado.revisar = false; estado.ruta = null; estado.desde = -1; estado.carpeta = null;
    estado.sel = -1; estado.aislado = -1; estado.gsel = -1; filtrar(); mostrarFicha();
    if (grupo.visible) encuadrar();
    return true;
  }
  // Un hecho no es un archivo: su texto ya viene en los datos.
  const leer = k => { const a = estado.datos.archivos[k]; return a.texto ? ctx.leerTexto(a.t, a.texto) : ctx.leer(rutaAbs(k), a.r.split('/').pop()); };
  function mostrarFicha() {
    // Solo en su sector: redibujar (por un cambio de calidad, p. ej.) no debe hacerla aparecer sobre otra constelación.
    const i = estado.sel; ficha.hidden = (i < 0 && estado.gsel < 0 && !estado.revisar && !estado.carpeta) || !estado.datos || M.sector !== SECTOR;
    if (ficha.hidden) { ficha.replaceChildren(); return; }
    if (estado.carpeta && i < 0 && estado.gsel < 0) { fichaCarpeta(); return; }
    if (estado.revisar && i < 0 && estado.gsel < 0) { fichaRevision(); return; }
    if (estado.gsel >= 0 && grafo.items[estado.gsel]) { fichaGrafo(); return; }
    if (i < 0) { ficha.hidden = true; return; }
    const d = estado.datos, p = d.proyectos[proy[i]], cerrar = btn('×', 'Soltar (Esc)', soltar, 'c-mini c-x');
    cerrar.setAttribute('aria-label', 'Soltar la selección');
    const marca = h('i', {class: 'c-pt', 'aria-hidden': 'true'}); marca.style.background = paleta[p.hue % paleta.length];
    const lista = (indices, titulo) => indices.length ? [h('h4', {text: titulo}), h('ul', {class: 'c-vecinos'}, ...indices.slice(0, 40).map(j =>
      h('li', {}, h('button', {type: 'button', onclick: () => seleccionar(j), title: d.archivos[arch[j]].r}, h('span', {text: d.archivos[arch[j]].t}), h('small', {text: proy[j] !== proy[i] ? nombreProy(proy[j]) : d.archivos[arch[j]].r.split('/').slice(1, -1).pop() ?? ''})))))] : [];
    if (arch[i] < 0) {
      const notas = [...porProyecto(proy[i])].sort((a, b) => d.archivos[arch[b]].k - d.archivos[arch[a]].k);
      ficha.replaceChildren(h('header', {}, marca, h('h3', {text: tipo[i] === NIVEL.hub ? p.n : 'Carpeta de ' + p.n}), cerrar),
        h('p', {class: 'c-ruta', text: `${p.c} notas en el proyecto`}),
        h('div', {class: 'c-acciones'}, btn(estado.aislado === proy[i] ? 'Ver todo' : 'Aislar lóbulo', 'Atenuar los demás proyectos', () => { estado.aislado = estado.aislado === proy[i] ? -1 : proy[i]; pintar(); mostrarFicha(); }, 'c-pri'), ...botonesGrafo(p.n), ...(ctx.accionesProyecto?.(p.n) ?? [])),
        ...lista(notas, 'Las más conectadas'));
      return;
    }
    const k = arch[i], a = d.archivos[k], vec = [...(vecinos[i] ?? [])].sort((x, y) => d.archivos[arch[y]].k - d.archivos[arch[x]].k);
    ficha.replaceChildren(
      h('header', {}, marca, h('h3', {text: a.t}), cerrar),
      h('p', {class: 'c-ruta', text: a.r, title: rutaAbs(k) || a.r}),
      h('p', {class: 'c-meta', text: `${p.n} · ${a.p.toLocaleString('es-CL')} palabras · ${a.k} conexiones${a.m ? ` · ${new Date(a.m * 1000).toLocaleDateString('es-CL')}` : ''}`}),
      ...(a.x ? [h('p', {class: 'c-extracto', text: a.x})] : []),
      ...(a.g.length ? [h('div', {class: 'c-tags'}, ...a.g.slice(0, 12).map(t => btn('#' + t, 'Buscar esta etiqueta', () => { campo.value = '#' + t; buscar(campo.value); }, 'c-tag')))] : []),
      h('div', {class: 'c-acciones'}, btn('Leer aquí', 'Abrir en el inspector', () => leer(k), 'c-pri'), ...(rutaAbs(k) ? [btn('Adjuntar al Director', 'Poner la ruta en el chat', () => ctx.adjuntar(rutaAbs(k)))] : []), ...(boveda ? [botonObsidian(rutaAbs(k))] : []),
        // Puentes de la memoria: a la conversación donde se anotó y a los archivos que nombra.
        ...(a.conversacion ? [btn('Ir a su conversación', 'La conversación donde se anotó', () => ctx.irAConversacion(a.conversacion))] : []),
        ...(a.menciona ?? []).slice(0, 6).map(m => btn(m.split(/[\\/]/).pop(), `Buscar ${m} en el cerebro de Archivos`, () => ctx.irAArchivo(m), 'c-tag')),
        btn(estado.aislado === proy[i] ? 'Ver todo' : 'Aislar lóbulo', 'Atenuar los demás proyectos', () => { estado.aislado = estado.aislado === proy[i] ? -1 : proy[i]; pintar(); mostrarFicha(); }),
        btn('Ruta hasta…', 'El camino más corto de enlaces hasta otra nota', () => { estado.desde = i; estado.ruta = null; pintar(); filtrado.textContent = `Ruta desde «${a.t}»: elige la nota de destino (clic o Ctrl+F).`; hud.classList.contains('plegado') && hud.querySelector('.c-plegar').click(); }),
        ...(ctx.accionesNota?.(rutaAbs(k)) ?? [])),
      ...(estado.ruta ? lista(estado.ruta, `Camino (${estado.ruta.length - 1} enlaces)`) : []),
      ...listaPosibles(i),

      ...lista(vec, `Enlazadas (${vec.length})`));
  }
  function* porProyecto(p) { for (let i = 0; i < N; i++) if (tipo[i] === NIVEL.nota && proy[i] === p) yield i; }

  /* ---------- búsqueda ---------- */
  function buscar(q, mover = false) {
    estado.busqueda = q.trim().toLowerCase(); estado.aciertos = []; estado.acierto = -1;
    const d = estado.datos;
    if (d && estado.busqueda) {
      const t = estado.busqueda, tag = t.startsWith('#') ? t.slice(1) : null;
      d.archivos.forEach((a, k) => {
        if (tag ? a.g.includes(tag) : a.t.toLowerCase().includes(t) || a.r.toLowerCase().includes(t) || a.g.some(g => g.includes(t))) estado.aciertos.push(deNota[k]);
      });
      estado.aciertos.sort((x, y) => d.archivos[arch[y]].k - d.archivos[arch[x]].k);
    }
    // Las que no se dibujan («máximo de nodos») también se encuentran: al elegir una, entra en el cerebro.
    const fuera = d && estado.busqueda ? (d.ocultas ?? []).filter(o => o.t.toLowerCase().includes(estado.busqueda) || o.r.toLowerCase().includes(estado.busqueda)) : [];
    ocultasEl.replaceChildren(...(fuera.length ? [h('small', {text: `${fuera.length} en notas no dibujadas`}), ...fuera.slice(0, 6).map(o => btn(o.t || o.r, o.r, () => traer(o.r)))] : []));
    cuenta.textContent = estado.busqueda ? `${estado.aciertos.length}${fuera.length ? ` +${fuera.length}` : ''}` : '';
    if (estado.sel >= 0) { estado.sel = -1; mostrarFicha(); }
    pintar();
    if (mover) saltar(0);
  }
  async function traer(rel) {
    estado.fijas.add(rel);
    campo.value = ''; buscar('');
    await cargar();
    const i = porRuta?.get(claveRuta(absDe(rel)));
    if (i !== undefined) seleccionar(i);
  }
  function saltar(paso) {
    const n = estado.aciertos.length; if (!n) return;
    estado.acierto = estado.acierto < 0 ? 0 : (estado.acierto + paso + n) % n;
    const i = estado.aciertos[estado.acierto];
    cuenta.textContent = `${estado.acierto + 1}/${n}`;
    estado.sel = i; pintar(); mostrarFicha(); volar(mundo(i), 150);
  }

  /* ---------- picking en pantalla ---------- */
  const mat = new THREE.Matrix4(), trasl = new THREE.Matrix4().makeTranslation(...sitio);
  const matriz = () => { camera.updateMatrixWorld(); return mat.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse).multiply(trasl).elements; };
  /** El nodo visible más cercano al cursor (≤14 px), prefiriendo hubs y lo que está delante. */
  function picar(x, y) {
    if (!estrellas) return -1;
    const t0 = performance.now(), e = matriz(), W = renderer.domElement.clientWidth, H = renderer.domElement.clientHeight;
    let mejor = -1, punt = Infinity;
    for (let i = 0; i < N; i++) {
      const px = pos[3 * i], py = pos[3 * i + 1], pz = pos[3 * i + 2], w = e[3] * px + e[7] * py + e[11] * pz + e[15];
      if (w <= 0) continue;
      const dx = ((e[0] * px + e[4] * py + e[8] * pz + e[12]) / w * .5 + .5) * W - x;
      if (dx > RADIO_PICK || dx < -RADIO_PICK) continue;
      const dy = (.5 - (e[1] * px + e[5] * py + e[9] * pz + e[13]) / w * .5) * H - y, d = Math.hypot(dx, dy);
      if (d > RADIO_PICK) continue;
      const v = d - (tipo[i] === NIVEL.hub ? 4 : 0) + w * .004 + (estado.aislado >= 0 && proy[i] !== estado.aislado ? 30 : 0);
      if (v < punt) { punt = v; mejor = i; }
    }
    estado.pickMs = performance.now() - t0;
    return mejor;
  }
  /** Posición en pantalla de un nodo (para las pruebas). */
  function enPantalla(i) {
    const e = matriz(), px = pos[3 * i], py = pos[3 * i + 1], pz = pos[3 * i + 2], w = e[3] * px + e[7] * py + e[11] * pz + e[15];
    const r = renderer.domElement.getBoundingClientRect();
    return w <= 0 ? null : {x: r.left + ((e[0] * px + e[4] * py + e[8] * pz + e[12]) / w * .5 + .5) * r.width, y: r.top + (.5 - (e[1] * px + e[5] * py + e[9] * pz + e[13]) / w * .5) * r.height};
  }
  const activo = () => grupo.visible && M.sector === SECTOR && !M.vuelo;
  const local = ev => { const r = renderer.domElement.getBoundingClientRect(); return [ev.clientX - r.left, ev.clientY - r.top]; };
  let abajo = null, ultimoClic = {t: 0, i: -1};
  renderer.domElement.addEventListener('pointerdown', e => { abajo = {x: e.clientX, y: e.clientY, t: performance.now()}; });
  renderer.domElement.addEventListener('pointerup', e => {
    const a = abajo; abajo = null;
    if (!a || e.button !== 0 || !activo() || Math.hypot(e.clientX - a.x, e.clientY - a.y) > 5 || performance.now() - a.t > 500) return;
    const [x, y] = local(e), i = picar(x, y), g = picarGrafo(x, y);
    if (g.k >= 0 && (i < 0 || g.d < 7)) { elegirTema(g.k); return; }
    if (i < 0) { soltar(); return; }
    const doble = ultimoClic.i === i && performance.now() - ultimoClic.t < 450;
    ultimoClic = {t: performance.now(), i};
    if (doble && arch[i] >= 0) leer(arch[i]); else seleccionar(i);
    if (arch[i] >= 0) ctx.alElegir?.(rutaAbs(arch[i])); // la estrella elegida se muestra también en el árbol
  });
  renderer.domElement.addEventListener('pointermove', e => {
    if (!activo() || abajo) return;
    if (!pideSobre) requestAnimationFrame(() => {
      const ev = pideSobre; pideSobre = null; if (!ev || !activo()) return;
      const i = picar(...local(ev));
      renderer.domElement.style.cursor = i >= 0 ? 'pointer' : 'grab';
      if (i !== estado.sobre) { estado.sobre = i; pintarFoco(); tEtiquetas = 0; }
    });
    pideSobre = e;
  });
  renderer.domElement.addEventListener('pointerleave', () => { pideSobre = null; if (estado.sobre >= 0) { estado.sobre = -1; pintarFoco(); tEtiquetas = 0; } });
  controls.addEventListener('start', () => { vuelo = null; });

  /* ---------- etiquetas: pool fijo con prioridad y sin solapes ---------- */
  function ponerEtiquetas() {
    const d = estado.datos; if (!d || !estrellas) { for (const e of etiquetas) e.o.visible = false; return; }
    const e = matriz(), W = renderer.domElement.clientWidth, H = renderer.domElement.clientHeight;
    // Los paneles cuentan como ocupados: una etiqueta debajo del HUD o de la ficha no se lee.
    const cajas = cajasDePaneles(renderer.domElement, [hud, ficha]);
    const choca = c => cajas.some(q => c[0] < q[2] && c[2] > q[0] && c[1] < q[3] && c[3] > q[1]);
    let k = 0;
    // Orden de prioridad: lo elegido, los proyectos y notas, y al final los temas de Graphify (que ya no les quitan sitio).
    const ponerGrafo = indices => {
      for (const j of indices) {
        const it = grafo.items[j]; if (!it || k >= cal.etiquetas) continue;
        const w = e[3] * it.v.x + e[7] * it.v.y + e[11] * it.v.z + e[15]; if (w <= 0) continue;
        const x = ((e[0] * it.v.x + e[4] * it.v.y + e[8] * it.v.z + e[12]) / w * .5 + .5) * W, y = (.5 - (e[1] * it.v.x + e[5] * it.v.y + e[9] * it.v.z + e[13]) / w * .5) * H;
        const nombre = it.com?.nombre ?? it.nodo.nombre, t = nombre.length > 34 ? nombre.slice(0, 33) + '…' : nombre, caja = [x - (t.length * 7 + 18) / 2, y - 28, x + (t.length * 7 + 18) / 2, y - 6];
        if (x < 0 || x > W || y < 0 || y > H || choca(caja)) continue;
        cajas.push(caja);
        const et = etiquetas[k++]; et.el.textContent = t; et.el.className = 'c-etq' + (j === estado.gsel ? ' sel' : ' graf'); et.o.position.copy(it.v); et.o.visible = true;
      }
    };
    if (estado.capas.graphify && estado.gsel >= 0) ponerGrafo([estado.gsel]);

    // Prioridad de las notas: la elegida, la que está bajo el cursor, los aciertos, los hubs y las cercanas a la cámara.
    const cand = [];
    if (estado.sel >= 0) cand.push(estado.sel);
    if (estado.sobre >= 0) cand.push(estado.sobre);
    if (estado.sel >= 0) cand.push(...[...(vecinos[estado.sel] ?? [])].sort((a, b) => d.archivos[arch[b]].k - d.archivos[arch[a]].k).slice(0, 8));
    if (estado.busqueda) cand.push(...estado.aciertos.slice(0, 10));
    cand.push(...hubDe.filter(i => tipo[i] === NIVEL.hub && (estado.aislado < 0 || proy[i] === estado.aislado)).sort((a, b) => d.proyectos[proy[b]].c - d.proyectos[proy[a]].c));
    const dist = camera.position.distanceTo(controls.target);
    if (dist < 420) for (const i of hubDe) if (tipo[i] === NIVEL.carpeta && (estado.sel < 0 || proy[i] === proy[estado.sel])) cand.push(i);
    cand.push(...masCercanos(camera, pos, N, Math.max(24, cal.etiquetas * 2), sitio));
    const medir = i => {
      if (i < 0) return null;
      const px = pos[3 * i], py = pos[3 * i + 1], pz = pos[3 * i + 2], w = e[3] * px + e[7] * py + e[11] * pz + e[15];
      if (w <= 0) return null;
      const x = ((e[0] * px + e[4] * py + e[8] * pz + e[12]) / w * .5 + .5) * W, y = (.5 - (e[1] * px + e[5] * py + e[9] * pz + e[13]) / w * .5) * H;
      if (x < 0 || x > W || y < 0 || y > H) return null;
      const texto = arch[i] >= 0 ? d.archivos[arch[i]].t : tipo[i] === NIVEL.hub ? nombreProy(proy[i]) : (d.archivos[arch[hijos[i].find(j => arch[j] >= 0) ?? -1]]?.r.split('/').slice(0, -1).pop() ?? '');
      if (!texto) return null;
      const t = texto.length > 34 ? texto.slice(0, 33) + '…' : texto;
      return {i, px, py, pz, x, y, t, ancho: t.length * (tipo[i] === NIVEL.hub ? 7.4 : 6.6) + 18};
    };
    const poner = m => {
      const et = etiquetas[k++];
      if (et.el.textContent !== m.t) et.el.textContent = m.t;
      const clase = 'c-etq' + (m.i === estado.sel || m.i === estado.sobre ? ' sel' : tipo[m.i] === NIVEL.hub ? ' hub' : '');
      if (et.el.className !== clase) et.el.className = clase;
      et.o.position.set(m.px, m.py, m.pz); et.o.visible = true;
    };
    etiquetasSinChoque(cand, {max: Math.max(0, cal.etiquetas - k), medir, poner, cajas});
    if (estado.capas.graphify && estado.detalle) ponerGrafo(grafo.items.map((_, j) => j).filter(j => grafo.items[j].g === estado.detalle && j !== estado.gsel).slice(0, 12));
    for (; k < N_ETIQUETAS; k++) etiquetas[k].o.visible = false;
  }

  /* ---------- API hacia lince.js ---------- */
  const api = {
    grupo,
    estado,
    botonObsidian,
    explorarGrafo,
    /** Nodo del hub de un proyecto, o -1. */
    nodoProyecto: nombre => hubProy[estado.datos?.proyectos.findIndex(x => x.n === nombre)] ?? -1,
    grafo,
    /** El mapa cambió de sector. `empezando`: al despegar; si no, al aterrizar. */
    sector(s, empezando) {
      const aqui = s === SECTOR;
      if (aqui) {
        grupo.visible = true; hud.hidden = false;
        if (empezando && estado.datos) Object.assign(M.SECTORES[SECTOR], {pos: vista(distanciaTotal()), tgt: centro.toArray()}); // el viaje aterriza ya encuadrado: sin segundo vuelo al llegar
        // Con datos, se refresca al aterrizar (ya quieto): reconstruir el 3D en pleno viaje daba tirones de 100-200 ms.
        if (!empezando || !estado.datos) cargar(estado.sucio);
        if (!empezando && estado.datos?.archivos.length && !encuadrado) { encuadrado = true; encuadrar(); }
      } else {
        hud.hidden = true; ficha.hidden = true; clearTimeout(tReintento); clearTimeout(tRefresco); vuelo = null;
        if (!empezando) grupo.visible = false; // se apaga al aterrizar: mientras vuela, se ve alejarse
      }
      if (aqui && !empezando) {
        mostrarFicha(); if (estado.visita === null && estado.datos) abrirVisita();
        if (pendientes.size && estrellas) { // lo que se leyó mientras mirabas otra cosa
          const a = estrellas.geometry.attributes.aPulso; for (const k of pendientes) a.array[k] = reloj - .6;
          a.needsUpdate = true; pendientes.clear();
        }
      }
      if (!aqui) {
        // La marca de «visto» se guarda al salir: lo que cambie desde ahora será «nuevo» la próxima vez.
        if (estado.visita !== null && estado.datos) localStorage.setItem(claveVisita(), String(Date.now()));
        estado.visita = null; listaAbierta?.cerrar();
      }
    },
    cuadro(t) {
      reloj = t;
      if (!grupo.visible || !estrellas) return;
      estrellas.material.uniforms.uTime.value = t;
      estrellas.material.uniforms.uRef.value = renderer.domElement.clientHeight * 1.15;
      if (anim) avanzarAnim();
      // Chispas: nunca en «Reducido» ni mientras las notas se están moviendo; las sueltas, solo estando en este sector.
      if (ctx.reducir()) impulsos.apagar(); else if (!anim) impulsos.cuadro(t, M.sector === SECTOR);
      if (destellos) { estrellas.geometry.attributes.aPulso.needsUpdate = true; destellos = false; }
      if (hilos.visible) { const e = (t - hilos.userData.t0) / 2.5; if (e >= 1) hilos.visible = false; else hilos.material.opacity = .9 * (1 - e * e) * Math.min(1, e * 8); }
      for (const r of RAYOS) if (r.l.visible) { const e = (t - r.t0) / .55; if (e >= 1) r.l.visible = r.chispas.visible = false; else r.l.material.opacity = r.chispas.material.opacity = 1 - e; }
      if (vuelo && (M.vuelo || M.viaje)) { vuelo.t0 = t; vuelo.desde = null; } // espera a que termine el viaje grande: nunca le pelea la cámara
      else if (vuelo) {
        vuelo.desde ??= {pos: camera.position.clone(), tgt: controls.target.clone()};
        const k = Math.min(1, (t - vuelo.t0) / vuelo.dur), e = k < .5 ? 4 * k * k * k : 1 - (-2 * k + 2) ** 3 / 2;
        camera.position.lerpVectors(vuelo.desde.pos, vuelo.hasta.pos, e); controls.target.lerpVectors(vuelo.desde.tgt, vuelo.hasta.tgt, e);
        if (k >= 1) vuelo = null;
      }
      estado.girando = giro.cuadro(M.sector === SECTOR && !M.vuelo && !vuelo && !anim && !ctx.reducir() && ctx.prefs().girar,
        estado.sel >= 0 || estado.gsel >= 0 || estado.sobre >= 0 || !!estado.busqueda || document.activeElement === campo);
      if (t - tEtiquetas > .15) { tEtiquetas = t; ponerEtiquetas(); }
    },
    /** `Esc`: suelta la estrella (o el lóbulo aislado). `false`: no había nada que soltar. */
    soltar: () => activo() && soltar(),
    enfocarBusqueda() { campo.focus(); campo.select(); },
    /** Un agente tocó un archivo (SSE): pulso en su estrella; si es nuevo, una sola recarga diferida. */
    tocado(abs) {
      if (!porRuta) return;
      const i = porRuta.get(claveRuta(abs));
      if (i === undefined) {
        if (!/\.md$/i.test(abs) || ocultas.has(claveRuta(abs))) return; // una nota oculta no es una nota nueva
        estado.sucio = true; clearTimeout(tRefresco);
        if (grupo.visible) tRefresco = setTimeout(() => cargar(true), 3000);
        return;
      }
      estado.tocados++;
      // El destello siempre; la ráfaga de chispas desde esa estrella, salvo en «Reducido».
      const a = estrellas.geometry.attributes.aPulso; a.array[indiceEst[i]] = reloj; a.needsUpdate = true; estado.pulsos++;
      if (!ctx.reducir() && grupo.visible) impulsos.lanzar(i, 1, 6);
    },
    rayos: () => estado.rayos ?? 0,
    /** Un agente EDITÓ una nota: hilos hacia las notas enlazadas, que destellan (lo que el cambio puede afectar). */
    impacto(abs) {
      const i = porRuta?.get(claveRuta(abs)), k = i === undefined ? -1 : indiceEst[i];
      if (k < 0 || !estrellas || ctx.reducir()) return 0;
      const p = estrellas.geometry.attributes.position.array, a = estrellas.geometry.attributes.aPulso;
      const vs = [...(vecinos[i] ?? [])].map(v => indiceEst[v]).filter(q => q >= 0).slice(0, MAXH);
      vs.forEach((q, j) => { hPos.set([p[3 * k], p[3 * k + 1], p[3 * k + 2], p[3 * q], p[3 * q + 1], p[3 * q + 2]], j * 6); a.array[q] = reloj; });
      if (!vs.length) return 0;
      hGeo.setDrawRange(0, vs.length * 2); hGeo.attributes.position.needsUpdate = a.needsUpdate = true;
      hilos.userData.t0 = reloj; hilos.visible = grupo.visible; estado.impactos = (estado.impactos ?? 0) + 1;
      return vs.length;
    },
    /** Un agente LEYÓ una nota: rayo hasta su estrella si este sector se ve; si no, queda pendiente y destella al entrar. */
    sinapsis(abs) {
      const i = porRuta?.get(claveRuta(abs)), k = i === undefined ? -1 : indiceEst[i];
      if (k < 0 || !estrellas || ctx.reducir()) return;
      if (grupo.visible && M.sector === SECTOR) rayo(k);
      else { pendientes.add(k); if (pendientes.size > 12) pendientes.delete(pendientes.values().next().value); }
    },
    /** Selecciona la nota de esa ruta (del árbol de archivos, de un wikilink o del historial). */
    enfocarRuta(abs, opc) { const i = porRuta?.get(claveRuta(abs)); if (i === undefined) return false; seleccionar(i, opc); return true; },
    /** Resalta un conjunto de rutas (puente desde el Historial). Devuelve cuántas se encontraron. */
    resaltar(rutas, titulo) {
      const nodos = rutas.map(r => porRuta?.get(claveRuta(r))).filter(i => i !== undefined);
      campo.value = ''; estado.sel = -1; estado.aislado = -1; mostrarFicha();
      estado.busqueda = nodos.length ? (titulo || 'conversación').toLowerCase() : ''; estado.aciertos = nodos; estado.acierto = -1;
      cuenta.textContent = nodos.length ? `${nodos.length}` : '';
      pintar();
      return nodos.length;
    },
    /** Destino de un `[[wikilink]]` visto desde la nota `desde` (ruta absoluta): la ruta absoluta, o `null`. */
    resolver(destino, desde) {
      const d = estado.datos; if (!d) return null;
      const t = destino.split('|')[0].split('#')[0].trim().replace(/\\/g, '/').replace(/\.md$/i, '').toLowerCase();
      if (!t) return null;
      const i = porRuta.get(claveRuta(desde)), base = i !== undefined ? d.archivos[arch[i]].r.split('/') : [];
      const todas = [...d.archivos, ...(d.ocultas ?? [])].map(a => a.r), rel = n => todas[n].replace(/\.md$/i, '').toLowerCase();
      let k = todas.findIndex((_, n) => rel(n) === t);
      if (k < 0 && base.length > 1) { const junto = `${base.slice(0, -1).join('/')}/${t}`.toLowerCase(); k = todas.findIndex((_, n) => rel(n) === junto); }
      if (k < 0) {
        const nombre = t.split('/').pop(), cands = todas.map((_, n) => n).filter(n => rel(n).split('/').pop() === nombre);
        k = cands.find(n => todas[n].split('/')[0] === base[0]) ?? cands[0] ?? -1;
      }
      return k >= 0 ? absDe(todas[k]) : null;
    },
    cargar,
    seleccionar,
    enPantalla,
    picar,
    /** Se aplica sin recargar: pool de chispas, etiquetas, halo, resolución y (si cambian) los tramos de los arcos. */
    calidad(n) {
      const antes = cal; cal = calidadDe(n);
      if (cal.impulsos !== impulsos.maximo()) { impulsos.tamano(cal.impulsos); }
      impulsos.resolucion(renderer.getPixelRatio());
      for (const o of [estrellas, grafo.puntos]) if (o) { o.material.uniforms.uPix.value = renderer.getPixelRatio(); o.material.uniforms.uHalo.value = cal.halo; }
      if (cal.arcos !== antes.arcos && estado.datos) construir(estado.datos);
      tEtiquetas = 0;
    },
    /** «Máximo de nodos» (0 = todos). */
    maximo(n) { if (n === estado.max) return; estado.max = n; estado.fijas.clear(); if (estado.datos) cargar(); },
    medidas: () => estado.datos ? {nodos: N, aristas: impulsos.aristas(), mostrando: estado.datos.archivos.length, total: estado.datos.total} : null,
    mostrarLista,
    /** Busca ese texto y va a la primera coincidencia. */
    buscarTexto(q) { campo.value = q; buscar(q, true); return estado.aciertos.length; },
    /** Selecciona el hecho con ese texto (cerebro de Memoria). */
    enfocarHecho(texto) {
      const t = texto.slice(0, 80), k = estado.datos?.archivos.findIndex(a => a.texto?.startsWith(t)) ?? -1;
      if (k < 0) return false;
      seleccionar(deNota[k]); return true;
    },
    enfocarCarpeta,
    destellar,
    /** ¿Está esa ruta (archivo o carpeta) en el cerebro? `null` si todavía no hay datos. */
    tiene: abs => porRuta ? porRuta.has(claveRuta(abs)) || ocultas.has(claveRuta(abs)) || notasBajo(abs).length > 0 : null,
    elegirTema,
    notas: () => estado.datos ? estado.datos.archivos.map((a, k) => ({nodo: deNota[k], ruta: a.r, titulo: a.t, conexiones: a.k})) : [],
    diagnostico: () => ({girando: !!estado.girando, chispas: impulsos.activos(), pool: impulsos.maximo(), topeEtiquetas: cal.etiquetas, aristas: impulsos.aristas(), ocultas: estado.datos?.ocultas?.length ?? 0, nodos: N, notas: estado.datos?.archivos.length ?? 0, sel: estado.sel, pickMs: estado.pickMs, pulsos: estado.pulsos, tocados: estado.tocados,
      etiquetas: etiquetas.filter(e => e.o.visible).length, grafos: estado.grafos.length, puntosGrafo: grafo.items.length, detalle: estado.detalle?.carpeta ?? null, memoria: renderer.info.memory.geometries, visible: grupo.visible}),
    liberar,
  };
  return api;
}
