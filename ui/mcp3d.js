/* Constelación de Herramientas (v20): los servidores MCP sobre un cristal (icosaedro). Cada servidor ocupa una cara, con las
   herramientas que se le han usado agrupadas sobre esa faceta; las aristas del cristal, tenues, dan la forma; los agentes que
   tienen cada servidor quedan alrededor, unidos por arcos. Solo muestra lo que ya muestra el panel MCP y los NOMBRES de las
   herramientas que algún agente usó (nunca argumentos ni variables de entorno). */
import {materialEstrellas, mezcla, calidadDe, crearGiro, cajasDePaneles, plegable, etiquetasSinChoque} from '/constelacion3d.js';
import {crearImpulsos} from '/impulsos3d.js';

export const ORIGEN_MCP = [-1440, 1450, -100];
const RADIO = 150, RADIO_PICK = 16, N_ETIQUETAS = 28;
const ESTADO = {ok: ['#4CC9B0', 'conectado'], auth: ['#E59A38', 'pide autenticación'], fallo: ['#D9534F', 'falló'], desconocido: ['#8E999C', 'sin comprobar']};
const norm = n => n.replace(/[^A-Za-z0-9_-]/g, '_');

export function crearHerramientas(ctx) {
  const {THREE, CSS2DObject, scene, camera, renderer, controls, M, h, contenedor} = ctx;
  const grupo = new THREE.Group(); grupo.position.set(...ORIGEN_MCP); grupo.visible = false; scene.add(grupo);
  const centro = new THREE.Vector3(...ORIGEN_MCP);
  const estado = {datos: null, texto: '', sel: -1, sobre: -1, busqueda: '', aciertos: [], acierto: -1, cargando: false, usos: 0, girando: false};
  let cal = calidadDe(ctx.prefs().calidad), nodos = [], estrellas = null, lineas = null, reloj = 0, tEtq = 0, tReintento = 0, vuelo = null, encuadrado = false, destellos = false;
  const giro = crearGiro({THREE, camera, controls, centro: () => centro});
  const impulsos = crearImpulsos({
    THREE, grupo, material: () => materialEstrellas(THREE, renderer.getPixelRatio(), reloj, cal.halo),
    alLlegar(i, fuerza) { const a = estrellas?.geometry.attributes.aPulso; if (a && reloj - 1.5 + .5 * fuerza > a.array[i]) { a.array[i] = reloj - 1.5 + .5 * fuerza; destellos = true; } },
  });
  impulsos.tamano(cal.impulsos);

  /* ---------- DOM ---------- */
  const btn = (texto, titulo, f, clase = '') => h('button', {type: 'button', class: ('c-btn ' + clase).trim(), title: titulo, text: texto, onclick: f});
  const campo = h('input', {type: 'search', class: 'c-buscar', placeholder: 'Buscar servidores o herramientas (Ctrl+F)', 'aria-label': 'Buscar en las herramientas'});
  const cuenta = h('span', {class: 'c-cuenta', 'aria-live': 'polite'});
  const info = h('div', {class: 'c-info', role: 'status', 'aria-live': 'polite'});
  const hud = h('div', {class: 'c-hud', hidden: '', role: 'region', 'aria-label': 'Controles de las herramientas'},
    h('div', {class: 'c-fila'}, campo, cuenta),
    h('div', {class: 'c-fila'}, btn('Encuadrar', 'Ver todo el cristal', () => { soltar(); encuadrar(); }), btn('Refrescar', 'Volver a consultar los servidores', () => cargar(true))),
    info);
  const ficha = h('aside', {class: 'c-ficha', hidden: '', 'aria-label': 'Ficha de la herramienta'});
  contenedor.append(hud, ficha);
  plegable(h, hud);
  campo.addEventListener('input', () => buscar(campo.value));
  campo.addEventListener('keydown', e => {
    if (e.key === 'Enter' && estado.aciertos.length) { estado.acierto = (estado.acierto + 1) % estado.aciertos.length; seleccionar(estado.aciertos[estado.acierto], false); }
    else if (e.key === 'Escape') { e.stopPropagation(); if (campo.value) { campo.value = ''; buscar(''); } else campo.blur(); }
  });
  const etiquetas = Array.from({length: N_ETIQUETAS}, () => { const el = h('div', {class: 'c-etq'}), o = new CSS2DObject(el); o.visible = false; o.center.set(.5, 1.35); grupo.add(o); return {el, o}; });

  /* ---------- datos y forma ---------- */
  async function cargar(forzar = false) {
    clearTimeout(tReintento);
    if (estado.cargando || !grupo.visible) return;
    estado.cargando = true; if (!estado.datos) info.textContent = 'Consultando los servidores…';
    try {
      if (forzar) await fetch('/api/mcp/refrescar', {method: 'POST'});
      const [m, u] = await Promise.all([fetch('/api/mcp').then(r => r.json()), fetch('/api/constelacion/mcp').then(r => r.ok ? r.json() : {herramientas: {}})]);
      const texto = JSON.stringify([m.mcp, u.herramientas]);
      if (texto !== estado.texto) { estado.texto = texto; construir(m.mcp, u.herramientas); }
      estado.cargando = false;
      informar(m);
      if (m.cargando && grupo.visible) tReintento = setTimeout(cargar, 2500);
    } catch (e) { info.textContent = `No se pudo leer: ${String(e.message ?? e).slice(0, 80)}`; estado.cargando = false; }
  }
  function informar(m) {
    const d = estado.datos; if (!d) return;
    const herr = nodos.filter(n => n.tipo === 'herramienta').length;
    info.textContent = m?.cargando ? 'Consultando «claude mcp list» (~15 s)…' : d.length ? `${d.length} servidores · ${herr} herramientas usadas` : 'No hay servidores MCP configurados.';
  }

  /** Las 20 caras del icosaedro (centro, normal y dos ejes sobre la cara), en un orden que reparte bien pocos servidores. */
  function caras() {
    const g = new THREE.IcosahedronGeometry(RADIO, 0), p = g.attributes.position, v = [];
    for (let i = 0; i < p.count; i += 3) {
      const [a, b, c] = [0, 1, 2].map(k => new THREE.Vector3().fromBufferAttribute(p, i + k));
      const medio = a.clone().add(b).add(c).divideScalar(3), n = medio.clone().normalize(), e1 = a.clone().sub(medio).normalize();
      v.push({medio, n, e1, e2: n.clone().cross(e1), vertices: [a, b, c]});
    }
    g.dispose();
    const orden = [v.shift()];
    while (v.length) { // la siguiente es la más lejos de las ya elegidas
      let mejor = 0, d = -1;
      v.forEach((x, i) => { const m = Math.min(...orden.map(o => o.medio.distanceTo(x.medio))); if (m > d) { d = m; mejor = i; } });
      orden.push(v.splice(mejor, 1)[0]);
    }
    return orden;
  }

  function liberar() {
    for (const o of [estrellas, lineas]) { if (!o) continue; grupo.remove(o); o.geometry.dispose(); o.material.dispose(); }
    estrellas = lineas = null; impulsos.fijar([]);
  }
  function construir(servidores, usos) {
    const antes = estado.sel >= 0 ? clave(nodos[estado.sel]) : null;
    liberar();
    estado.datos = [...servidores].sort((a, b) => a.nombre.localeCompare(b.nombre));
    const cs = caras(), agentes = [...new Set(estado.datos.flatMap(s => s.agentes))].sort();
    nodos = [];
    const trazos = [], tintes = [], aristas = [];
    const linea = (A, B, color, f) => { trazos.push(A.x, A.y, A.z, B.x, B.y, B.z); for (let k = 0; k < 2; k++) tintes.push(color.r * f, color.g * f, color.b * f); };
    // El cristal: sus 30 aristas, tenues, para que se lea la forma.
    const hueso = new THREE.Color('#9FB4C4'), vistas = new Set();
    for (const c of cs) for (let k = 0; k < 3; k++) {
      const [A, B] = [c.vertices[k], c.vertices[(k + 1) % 3]], id = [A, B].map(x => x.toArray().map(Math.round).join()).sort().join('|');
      if (!vistas.has(id)) { vistas.add(id); linea(A, B, hueso, .2); }
    }
    const iAgente = new Map();
    agentes.forEach((a, k) => {
      const ang = k / Math.max(1, agentes.length) * Math.PI * 2, p = new THREE.Vector3(Math.cos(ang) * RADIO * 1.75, -RADIO * .25, Math.sin(ang) * RADIO * 1.75);
      iAgente.set(a, nodos.push({tipo: 'agente', id: a, nombre: ctx.nombreAgente(a), p, color: new THREE.Color(ctx.colorAgente(a)), tam: 15}) - 1);
    });
    estado.datos.forEach((s, k) => {
      const c = cs[k % cs.length], color = new THREE.Color((ESTADO[s.estado] ?? ESTADO.desconocido)[0]), alza = 1.05 + Math.floor(k / cs.length) * .22;
      const base = c.medio.clone().multiplyScalar(alza), iS = nodos.push({tipo: 'servidor', id: s.nombre, nombre: s.nombre, s, p: base, color, tam: 30}) - 1;
      const herr = usos[norm(s.nombre)] ?? [];
      herr.slice(0, 40).forEach((t, j) => {
        const r = 12 + 30 * Math.sqrt((j + .5) / Math.max(6, herr.length)), th = j * 2.399963;
        const p = base.clone().addScaledVector(c.e1, Math.cos(th) * r).addScaledVector(c.e2, Math.sin(th) * r).addScaledVector(c.n, 3);
        const iT = nodos.push({tipo: 'herramienta', id: `${norm(s.nombre)}/${t.nombre}`, nombre: t.nombre, usos: t.usos, servidor: iS, p, color, tam: 8 + Math.min(8, Math.log2(1 + t.usos) * 2)}) - 1;
        linea(base, p, color, .45);
        aristas.push({a: iS, b: iT, A: base.toArray(), B: p.toArray(), M: null, color});
      });
      for (const a of s.agentes) {
        const iA = iAgente.get(a), A = nodos[iA].p, medio = A.clone().add(base).multiplyScalar(.5).multiplyScalar(1.28);
        const en = t => new THREE.Vector3((1 - t) ** 2 * A.x + 2 * (1 - t) * t * medio.x + t * t * base.x, (1 - t) ** 2 * A.y + 2 * (1 - t) * t * medio.y + t * t * base.y, (1 - t) ** 2 * A.z + 2 * (1 - t) * t * medio.z + t * t * base.z);
        for (let q = 0; q < cal.arcos; q++) linea(en(q / cal.arcos), en((q + 1) / cal.arcos), nodos[iA].color, .22);
        aristas.push({a: iA, b: iS, A: A.toArray(), B: base.toArray(), M: medio.toArray(), color: nodos[iA].color});
      }
    });
    const n = nodos.length, P = new Float32Array(n * 3), C = new Float32Array(n * 3), T = new Float32Array(n), A = new Float32Array(n), U = new Float32Array(n).fill(-100), rgb = {};
    nodos.forEach((x, i) => { x.p.toArray(P, 3 * i); x.color.getRGB(rgb, THREE.SRGBColorSpace); C.set([rgb.r, rgb.g, rgb.b], 3 * i); T[i] = x.tam; A[i] = x.tipo === 'herramienta' ? .75 : .95; });
    // MCP nuevo (v27): el servidor que aparece con el cristal a la vista se forma con un pulso fuerte (y sus herramientas, uno suave).
    const ahora = new Set(estado.datos.map(s => s.nombre)), nuevos = estado.conocidos ? [...ahora].filter(x => !estado.conocidos.has(x)) : [];
    if (nuevos.length && !ctx.reducir?.()) nodos.forEach((x, i) => { if (x.tipo === 'servidor' && nuevos.includes(x.id)) U[i] = reloj; else if (x.tipo === 'herramienta' && nuevos.includes(nodos[x.servidor].id)) U[i] = reloj - .8; });
    estado.nuevos = nuevos.length; estado.conocidos = ahora;
    const g = new THREE.BufferGeometry();
    for (const [nombre, datos, m] of [['position', P, 3], ['aColor', C, 3], ['aSize', T, 1], ['aAlpha', A, 1], ['aPulso', U, 1]]) g.setAttribute(nombre, new THREE.BufferAttribute(datos, m));
    estrellas = new THREE.Points(g, materialEstrellas(THREE, renderer.getPixelRatio(), reloj, cal.halo)); estrellas.frustumCulled = false; grupo.add(estrellas);
    estrellas.userData = {tam: T.slice(), al: A.slice()};
    const gl = new THREE.BufferGeometry();
    gl.setAttribute('position', new THREE.BufferAttribute(new Float32Array(trazos), 3)); gl.setAttribute('color', new THREE.BufferAttribute(new Float32Array(tintes), 3));
    lineas = new THREE.LineSegments(gl, new THREE.LineBasicMaterial({vertexColors: true, opacity: .9, ...mezcla(THREE)})); lineas.frustumCulled = false; grupo.add(lineas);
    impulsos.fijar(aristas);
    estado.sel = antes ? nodos.findIndex(x => clave(x) === antes) : -1;
    pintar(); mostrarFicha();
    if (n && !encuadrado && M.sector === 'mcp') { encuadrado = true; encuadrar(); }
  }
  const clave = x => x ? `${x.tipo}:${x.id}` : null;

  /** Lo elegido (o lo buscado) y lo que toca con él se ven; el resto se atenúa. */
  function vecinos(i) {
    const x = nodos[i], v = new Set([i]);
    if (x.tipo === 'herramienta') v.add(x.servidor);
    nodos.forEach((y, j) => {
      if (y.tipo === 'herramienta' && y.servidor === i) v.add(j);
      if (x.tipo === 'agente' && y.tipo === 'servidor' && y.s.agentes.includes(x.id)) v.add(j);
      if (x.tipo === 'servidor' && y.tipo === 'agente' && x.s.agentes.includes(y.id)) v.add(j);
    });
    return v;
  }
  function pintar() {
    if (!estrellas) return;
    const {tam, al} = estrellas.userData, A = estrellas.geometry.attributes.aAlpha, T = estrellas.geometry.attributes.aSize;
    const ac = estado.busqueda ? new Set(estado.aciertos) : null, v = estado.sel >= 0 ? vecinos(estado.sel) : null;
    nodos.forEach((_, i) => { const f = v ? (v.has(i) ? 1 : .14) : ac ? (ac.has(i) ? 1 : .12) : 1; A.array[i] = al[i] * f; T.array[i] = tam[i] * (i === estado.sel ? 1.5 : 1); });
    A.needsUpdate = T.needsUpdate = true;
    lineas.material.opacity = v || ac ? .35 : .9;
  }
  function buscar(q) {
    estado.busqueda = q.trim().toLowerCase(); estado.acierto = -1;
    estado.aciertos = estado.busqueda ? nodos.map((_, i) => i).filter(i => nodos[i].nombre.toLowerCase().includes(estado.busqueda)) : [];
    cuenta.textContent = estado.busqueda ? `${estado.aciertos.length}` : '';
    estado.sel = -1; pintar(); mostrarFicha();
  }

  /* ---------- cámara, selección y ficha ---------- */
  const mundo = i => nodos[i].p.clone().add(centro);
  function mover(posicion, mira, dur) {
    if (ctx.reducir()) { camera.position.copy(posicion); controls.target.copy(mira); vuelo = null; return; }
    vuelo = {t0: reloj, dur, desde: {pos: camera.position.clone(), tgt: controls.target.clone()}, hasta: {pos: posicion, tgt: mira}};
  }
  function vistaTotal() {
    const asp = camera.aspect || 1, d = Math.min(2000, RADIO * 2 / Math.sin(Math.atan(Math.tan(camera.fov * Math.PI / 360) * Math.min(1, asp))));
    Object.assign(M.SECTORES.mcp, {pos: [centro.x, centro.y + d * .45, centro.z + d * .9], tgt: centro.toArray()});
    return new THREE.Vector3(...M.SECTORES.mcp.pos);
  }
  const encuadrar = () => mover(vistaTotal(), centro.clone(), .8);
  function seleccionar(i, volarA = true) {
    if (i < 0 || i >= nodos.length) return;
    estado.sel = i; pintar(); mostrarFicha();
    if (volarA) { const p = mundo(i); mover(p.clone().addScaledVector(p.clone().sub(centro).normalize().add(new THREE.Vector3(0, .25, 0)).normalize(), nodos[i].tipo === 'servidor' ? 170 : 200), p, .7); }
  }
  function soltar() {
    if (estado.sel < 0) return false;
    estado.sel = -1; pintar(); mostrarFicha();
    if (grupo.visible) encuadrar();
    return true;
  }
  function mostrarFicha() {
    const x = nodos[estado.sel];
    ficha.hidden = !x || M.sector !== 'mcp';
    if (ficha.hidden) { ficha.replaceChildren(); return; }
    const cerrar = btn('×', 'Soltar (Esc)', soltar, 'c-mini c-x'); cerrar.setAttribute('aria-label', 'Soltar la selección');
    const marca = h('i', {class: 'c-pt', 'aria-hidden': 'true'}); marca.style.background = x.color.getStyle();
    const cab = h('header', {}, marca, h('h3', {text: x.nombre}), cerrar);
    const lista = (titulo, indices, nota) => indices.length ? [h('h4', {text: titulo}), h('ul', {class: 'c-vecinos'}, ...indices.map(j => h('li', {}, h('button', {type: 'button', onclick: () => seleccionar(j)}, h('span', {text: nodos[j].nombre}), h('small', {text: nota(nodos[j])})))))] : [];
    const de = (tipo, f) => nodos.map((_, j) => j).filter(j => nodos[j].tipo === tipo && f(nodos[j], j));
    if (x.tipo === 'servidor') {
      const s = x.s, herr = de('herramienta', y => y.servidor === estado.sel).sort((a, b) => nodos[b].usos - nodos[a].usos);
      ficha.replaceChildren(cab,
        h('p', {class: 'c-meta', text: `Servidor MCP · ${(ESTADO[s.estado] ?? ESTADO.desconocido)[1]} · ${s.origen}`}),
        ...(s.destino ? [h('p', {class: 'c-ruta', text: s.destino})] : []),
        ...(s.estado !== 'ok' && s.detalle ? [h('p', {class: 'c-extracto', text: `${s.estado === 'fallo' ? 'Último error' : 'Detalle'}: ${s.detalle}`})] : []),
        ...lista('Agentes que lo tienen', de('agente', y => s.agentes.includes(y.id)), () => ''),
        ...(herr.length ? lista(`Herramientas usadas (${herr.length})`, herr, y => `${y.usos}`) : [h('p', {class: 'c-meta', text: 'Ningún agente le ha usado herramientas todavía (la lista completa no se consulta).'})]));
      return;
    }
    if (x.tipo === 'herramienta') {
      ficha.replaceChildren(cab, h('p', {class: 'c-meta', text: `Herramienta de ${nodos[x.servidor].nombre} · usada ${x.usos} vez(es)`}), h('div', {class: 'c-acciones'}, btn('Ver su servidor', 'Ir al servidor', () => seleccionar(x.servidor), 'c-pri')));
      return;
    }
    ficha.replaceChildren(cab, h('p', {class: 'c-meta', text: 'Agente'}), ...lista('Sus servidores', de('servidor', y => y.s.agentes.includes(x.id)), y => (ESTADO[y.s.estado] ?? ESTADO.desconocido)[1]));
  }

  /* ---------- picking y etiquetas ---------- */
  const mat = new THREE.Matrix4(), trasl = new THREE.Matrix4().makeTranslation(...ORIGEN_MCP);
  function proyectar() {
    camera.updateMatrixWorld();
    const e = mat.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse).multiply(trasl).elements, W = renderer.domElement.clientWidth, H = renderer.domElement.clientHeight;
    return i => {
      const {x, y, z} = nodos[i].p, w = e[3] * x + e[7] * y + e[11] * z + e[15];
      return w <= 0 ? null : {x: ((e[0] * x + e[4] * y + e[8] * z + e[12]) / w * .5 + .5) * W, y: (.5 - (e[1] * x + e[5] * y + e[9] * z + e[13]) / w * .5) * H, w};
    };
  }
  function picar(x, y) {
    if (!estrellas) return -1;
    const p = proyectar();
    let mejor = -1, punt = Infinity;
    nodos.forEach((n, i) => { const s = p(i); if (!s) return; const d = Math.hypot(s.x - x, s.y - y); const v = d - (n.tipo === 'servidor' ? 6 : 0) + s.w * .004; if (d <= RADIO_PICK && v < punt) { punt = v; mejor = i; } });
    return mejor;
  }
  const activo = () => grupo.visible && M.sector === 'mcp' && !M.vuelo;
  const local = ev => { const r = renderer.domElement.getBoundingClientRect(); return [ev.clientX - r.left, ev.clientY - r.top]; };
  let abajo = null, pide = null;
  renderer.domElement.addEventListener('pointerdown', e => { abajo = {x: e.clientX, y: e.clientY, t: performance.now()}; });
  renderer.domElement.addEventListener('pointerup', e => {
    const a = abajo; abajo = null;
    if (!a || e.button !== 0 || !activo() || Math.hypot(e.clientX - a.x, e.clientY - a.y) > 5 || performance.now() - a.t > 500) return;
    const i = picar(...local(e));
    if (i < 0) soltar(); else seleccionar(i);
  });
  renderer.domElement.addEventListener('pointermove', e => {
    if (!activo() || abajo) return;
    if (!pide) requestAnimationFrame(() => { const ev = pide; pide = null; if (!ev || !activo()) return; estado.sobre = picar(...local(ev)); renderer.domElement.style.cursor = estado.sobre >= 0 ? 'pointer' : 'grab'; tEtq = 0; });
    pide = e;
  });
  renderer.domElement.addEventListener('pointerleave', () => { pide = null; estado.sobre = -1; });
  controls.addEventListener('start', () => { vuelo = null; });
  function ponerEtiquetas() {
    let k = 0;
    if (estrellas) {
      const p = proyectar();
      const de = tipo => nodos.map((_, i) => i).filter(i => nodos[i].tipo === tipo);
      // Prioridad: la elegida, la que está bajo el cursor, los aciertos, los servidores (hubs), los agentes, los vecinos y
      // lo más cercano a la cámara.
      const cerca2 = i => {
        const p = nodos[i].p, dx = p.x + ORIGEN_MCP[0] - camera.position.x, dy = p.y + ORIGEN_MCP[1] - camera.position.y, dz = p.z + ORIGEN_MCP[2] - camera.position.z;
        return dx * dx + dy * dy + dz * dz;
      };
      const cerca = nodos.map((_, i) => i).sort((a, b) => cerca2(a) - cerca2(b)).slice(0, Math.max(24, cal.etiquetas * 2));
      const pedidos = [estado.sel, estado.sobre, ...estado.aciertos.slice(0, 6), ...de('servidor'), ...de('agente'), ...(estado.sel >= 0 ? [...vecinos(estado.sel)] : []), ...cerca];
      etiquetasSinChoque(pedidos, {
        max: Math.min(N_ETIQUETAS, cal.etiquetas),
        cajas: cajasDePaneles(renderer.domElement, [hud, ficha]),
        medir: i => {
          if (i < 0) return null;
          const s = p(i); if (!s || s.x < 0 || s.x > renderer.domElement.clientWidth || s.y < 0 || s.y > renderer.domElement.clientHeight) return null;
          const n = nodos[i].nombre, t = n.length > 30 ? n.slice(0, 29) + '…' : n;
          return {i, x: s.x, y: s.y, t, tipo: nodos[i].tipo, ancho: t.length * 7 + 18};
        },
        poner: m => {
          const et = etiquetas[k++];
          et.el.textContent = m.t; et.el.className = 'c-etq' + (m.i === estado.sel || m.i === estado.sobre ? ' sel' : m.tipo === 'servidor' ? ' hub' : '');
          et.o.position.copy(nodos[m.i].p); et.o.visible = true;
        },
      });
    }
    for (; k < N_ETIQUETAS; k++) etiquetas[k].o.visible = false;
  }

  return {
    grupo,
    estado,
    sector(s, empezando) {
      const aqui = s === 'mcp';
      if (aqui) {
        grupo.visible = true; hud.hidden = false;
        if (empezando || !estado.datos) { vistaTotal(); cargar(); }
        if (!empezando) { if (estado.datos && !encuadrado) { encuadrado = true; encuadrar(); } mostrarFicha(); }
      } else {
        hud.hidden = true; ficha.hidden = true; vuelo = null; clearTimeout(tReintento);
        if (!empezando) grupo.visible = false;
      }
    },
    cuadro(t) {
      reloj = t;
      if (!grupo.visible || !estrellas) return;
      estrellas.material.uniforms.uTime.value = t;
      estrellas.material.uniforms.uRef.value = renderer.domElement.clientHeight * 1.15;
      if (ctx.reducir()) impulsos.apagar(); else impulsos.cuadro(t, M.sector === 'mcp');
      if (destellos) { estrellas.geometry.attributes.aPulso.needsUpdate = true; destellos = false; }
      if (vuelo && (M.vuelo || M.viaje)) { vuelo.t0 = t; vuelo.desde = null; } // espera a que termine el viaje grande: nunca le pelea la cámara
      else if (vuelo) {
        vuelo.desde ??= {pos: camera.position.clone(), tgt: controls.target.clone()};
        const k = Math.min(1, (t - vuelo.t0) / vuelo.dur), e = k < .5 ? 4 * k * k * k : 1 - (-2 * k + 2) ** 3 / 2;
        camera.position.lerpVectors(vuelo.desde.pos, vuelo.hasta.pos, e); controls.target.lerpVectors(vuelo.desde.tgt, vuelo.hasta.tgt, e);
        if (k >= 1) vuelo = null;
      }
      estado.girando = giro.cuadro(M.sector === 'mcp' && !M.vuelo && !vuelo && !ctx.reducir() && ctx.prefs().girar, estado.sel >= 0 || estado.sobre >= 0 || !!estado.busqueda || document.activeElement === campo);
      if (t - tEtq > .15) { tEtq = t; ponerEtiquetas(); }
    },
    /** Un agente llamó a una herramienta: destella ella, su servidor y (salvo en «Reducido») sale una chispa del agente. */
    usar(agente, nombre) {
      const m = /^mcp__(.+?)__(.+)$/.exec(nombre); if (!m || !estrellas) return false;
      const iS = nodos.findIndex(x => x.tipo === 'servidor' && norm(x.id) === m[1]); if (iS < 0) return false;
      const iT = nodos.findIndex(x => x.tipo === 'herramienta' && x.id === `${m[1]}/${m[2]}`), a = estrellas.geometry.attributes.aPulso;
      for (const i of [iS, iT]) if (i >= 0) a.array[i] = reloj;
      a.needsUpdate = true; estado.usos++;
      if (iT < 0 && grupo.visible) { clearTimeout(tReintento); tReintento = setTimeout(cargar, 2000); } // herramienta nueva
      const iA = nodos.findIndex(x => x.tipo === 'agente' && x.id === agente);
      if (iA >= 0 && grupo.visible && !ctx.reducir()) impulsos.lanzar(iA, 1, 3);
      return true;
    },
    soltar: () => activo() && soltar(),
    enfocarBusqueda() { campo.focus(); campo.select(); },
    enfocarServidor(nombre) { const i = nodos.findIndex(x => x.tipo === 'servidor' && x.id === nombre); if (i < 0) return false; seleccionar(i); return true; },
    cargar,
    seleccionar,
    picar,
    enPantalla: i => { const s = proyectar()(i), r = renderer.domElement.getBoundingClientRect(); return s && {x: r.left + s.x, y: r.top + s.y}; },
    nodos: () => nodos.map((x, i) => ({i, tipo: x.tipo, nombre: x.nombre})),
    calidad(n) {
      const antes = cal; cal = calidadDe(n);
      if (cal.impulsos !== impulsos.maximo()) impulsos.tamano(cal.impulsos);
      impulsos.resolucion(renderer.getPixelRatio());
      if (estrellas) { estrellas.material.uniforms.uPix.value = renderer.getPixelRatio(); estrellas.material.uniforms.uHalo.value = cal.halo; }
      if (cal.arcos !== antes.arcos && estado.datos) estado.texto = '', cargar();
      tEtq = 0;
    },
    medidas: () => estado.datos ? {nodos: nodos.length, aristas: impulsos.aristas(), mostrando: nodos.length, total: nodos.length} : null,
    diagnostico: () => ({nodos: nodos.length, servidores: nodos.filter(x => x.tipo === 'servidor').length, herramientas: nodos.filter(x => x.tipo === 'herramienta').length, agentes: nodos.filter(x => x.tipo === 'agente').length, sel: estado.sel, visible: grupo.visible, usos: estado.usos, chispas: impulsos.activos(), girando: !!estado.girando}),
  };
}
