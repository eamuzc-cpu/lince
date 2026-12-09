/* Los cerebros y constelaciones en el teléfono (v21), SOLO LECTURA: Archivos, Memoria, Historial y MCP. Las posiciones vienen
   del PC (salvo el cristal MCP, que se arma aquí). Nada se guarda en el teléfono: al salir del sector se libera todo. */
import {calidadInfo} from '/movil/ajustes.js';

const PALETA = ['#E59A38', '#4CC9B0', '#8FB8DE', '#B79CF2', '#8CC36A', '#E58FB0', '#D9C36A', '#79A8F0', '#D29A7A', '#A9B6B9', '#66CBD6', '#E0716B'];
const PALETA_MEMORIA = ['#F2B35E', '#E5788A', '#A8D36B', '#F0D06A', '#D98BD6', '#7FD6B4', '#F29A6B', '#C9C27A'];
export const ESTADO_MCP = {ok: ['#4CC9B0', 'conectado'], auth: ['#E59A38', 'pide autenticación'], fallo: ['#D9534F', 'falló'], desconocido: ['#8E999C', 'sin comprobar']};
const RADIO_TOQUE = 24; // un dedo, no un ratón
const llano = s => s.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();

/** El cristal MCP del PC (`mcp3d.js`): un servidor por cara del icosaedro, sus herramientas sobre la faceta y los agentes
 *  alrededor. Devuelve la misma forma que mandan los demás sectores. */
function cristal(THREE, v, agente) {
  const R = 150, g = new THREE.IcosahedronGeometry(R, 0), p = g.attributes.position, libres = [];
  const huesos = [], vistas = new Set();
  for (let i = 0; i < p.count; i += 3) {
    const [a, b, c] = [0, 1, 2].map(k => new THREE.Vector3().fromBufferAttribute(p, i + k));
    const medio = a.clone().add(b).add(c).divideScalar(3), n = medio.clone().normalize(), e1 = a.clone().sub(medio).normalize();
    libres.push({medio, e1, e2: n.clone().cross(e1), n});
    for (const [x, y] of [[a, b], [b, c], [c, a]]) {
      const id = [x, y].map(z => z.toArray().map(Math.round).join()).sort().join('|');
      if (!vistas.has(id)) { vistas.add(id); huesos.push(...x.toArray(), ...y.toArray()); }
    }
  }
  g.dispose();
  const caras = [libres.shift()];
  while (libres.length) { // la siguiente es la más lejos de las ya elegidas
    let mejor = 0, d = -1;
    libres.forEach((x, i) => { const m = Math.min(...caras.map(o => o.medio.distanceTo(x.medio))); if (m > d) { d = m; mejor = i; } });
    caras.push(libres.splice(mejor, 1)[0]);
  }
  const m = {sector: 'mcp', leer: v.leer, grupos: [], nodos: [], t: [], id: [], d: [], m: [], aristas: [], piel: [], huesos, colores: []};
  const nodo = (q, tipo, titulo, detalle, color) => { m.nodos.push([q.x, q.y, q.z, tipo, 0]); m.t.push(titulo); m.id.push(''); m.d.push(detalle); m.m.push(0); m.colores.push(color); return m.nodos.length - 1; };
  const servidores = [...v.servidores].sort((a, b) => a.nombre.localeCompare(b.nombre));
  const agentes = [...new Set(servidores.flatMap(s => s.agentes))].sort(), iAgente = new Map();
  agentes.forEach((id, k) => {
    const ang = k / Math.max(1, agentes.length) * Math.PI * 2, a = agente(id);
    iAgente.set(id, nodo(new THREE.Vector3(Math.cos(ang) * R * 1.6, -R * .25, Math.sin(ang) * R * 1.6), 2, a.nombre, 'agente', a.color));
  });
  servidores.forEach((s, k) => {
    const c = caras[k % caras.length], color = (ESTADO_MCP[s.estado] ?? ESTADO_MCP.desconocido)[0], base = c.medio.clone().multiplyScalar(1.05 + Math.floor(k / caras.length) * .22);
    const is = nodo(base, 0, s.nombre, `servidor MCP · ${(ESTADO_MCP[s.estado] ?? ESTADO_MCP.desconocido)[1]}`, color);
    s.herramientas.forEach((t, j) => {
      const r = 12 + 30 * Math.sqrt((j + .5) / Math.max(6, s.herramientas.length)), th = j * 2.399963;
      m.aristas.push([is, nodo(base.clone().addScaledVector(c.e1, Math.cos(th) * r).addScaledVector(c.e2, Math.sin(th) * r).addScaledVector(c.n, 3), 1, t.nombre, `usada ${t.usos} vez(es)`, color)]);
    });
    for (const a of s.agentes) m.aristas.push([iAgente.get(a), is]);
  });
  m.total = m.mostrando = servidores.length;
  return m;
}

/**
 * `pedir(url)` → JSON; `sesion()` → id de la pestaña; `agente(id)` → `{nombre, color}`; `abrir(item)` muestra la ficha.
 * `ui`: {lienzo, buscar, resultados, info}.
 */
export function crearCerebros(ui, {pedir, sesion, agente, abrir}) {
  let sector = null, datos = null, tres = null, turno = 0, tReintento = 0, sel = -1;
  let op = {calidad: 3, rotar: true, reducir: false, visible: true};

  function quitar() { tres?.quitar(); tres = null; }

  async function cargar() {
    const mio = ++turno, cual = sector;
    clearTimeout(tReintento);
    if (!cual) return;
    ui.info.textContent = 'Cargando…';
    try {
      const [THREE, {OrbitControls}, {CSS2DRenderer, CSS2DObject}] = await Promise.all([
        import('three'), import('three/addons/controls/OrbitControls.js'), import('three/addons/renderers/CSS2DRenderer.js')]);
      let v = await pedir(`/api/movil/cerebro/${cual}?sesion=${encodeURIComponent(sesion() ?? '')}&calidad=${op.calidad}`);
      if (mio !== turno) return;
      if (v.calentando) { ui.info.textContent = 'Tu PC está leyendo la bóveda…'; tReintento = setTimeout(cargar, 2000); return; }
      if (cual === 'mcp') v = cristal(THREE, v, agente);
      quitar(); datos = v; sel = -1;
      ui.info.textContent = !v.nodos.length ? 'Todavía no hay nada aquí.' : v.mostrando < v.total ? `mostrando ${v.mostrando.toLocaleString('es-CL')} de ${v.total.toLocaleString('es-CL')}` : `${v.total.toLocaleString('es-CL')} ${{archivos: 'notas', memoria: 'memorias', historial: 'conversaciones', mcp: 'servidores'}[cual]}`;
      buscar();
      try { tres = montar(THREE, OrbitControls, CSS2DRenderer, CSS2DObject); }
      catch (e) { console.warn('sin WebGL', e); ui.lienzo.replaceChildren(); ui.info.textContent = 'Este teléfono no muestra 3D: usa el buscador.'; }
    } catch (e) {
      if (mio === turno) ui.info.textContent = `No se pudo cargar: ${String(e.message ?? e).slice(0, 80)}`;
    }
  }

  function montar(THREE, OrbitControls, CSS2DRenderer, CSS2DObject) {
    const v = datos, n = v.nodos.length;
    if (!n) return null;
    const Q = calidadInfo(op.calidad, 0), pr = Math.min(devicePixelRatio, Q.pr);
    const render = new THREE.WebGLRenderer({antialias: false, alpha: true, powerPreference: Q.fps <= 30 ? 'low-power' : 'default'});
    render.setPixelRatio(pr);
    const rotulos = new CSS2DRenderer(); rotulos.domElement.className = 'etiquetas';
    ui.lienzo.replaceChildren(render.domElement, rotulos.domElement);
    const escena = new THREE.Scene(), camara = new THREE.PerspectiveCamera(50, 1, 1, 6000);
    const control = new OrbitControls(camara, ui.lienzo); // 1 dedo gira, 2 acercan
    control.enablePan = false; control.enableDamping = !op.reducir; control.autoRotateSpeed = .8;

    const paleta = v.sector === 'memoria' ? PALETA_MEMORIA : PALETA, color = new THREE.Color();
    const colorDe = i => color.set(v.colores?.[i] ?? (v.nodos[i][3] === 2 && v.sector !== 'mcp' ? '#E59A38' : paleta[(v.grupos[v.nodos[i][4]]?.hue ?? 0) % paleta.length]));
    const pos = new Float32Array(n * 3), col = new Float32Array(n * 3), tam = new Float32Array(n), alfa = new Float32Array(n);
    const base = v.sector === 'archivos' ? Math.max(6, Math.min(14, 300 / Math.sqrt(n))) : 20; // pocas estrellas, más grandes
    v.nodos.forEach((x, i) => {
      pos.set(x.slice(0, 3), i * 3); colorDe(i).toArray(col, i * 3);
      tam[i] = x[3] === 0 ? (v.t[i] ? base * 1.7 : base * .6) : x[3] === 2 ? base * .8 : base; alfa[i] = x[3] === 0 && !v.t[i] ? .35 : .92;
    });
    const material = () => new THREE.ShaderMaterial({
      uniforms: {uRef: {value: 600}, uPix: {value: pr}}, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending,
      vertexShader: 'attribute vec3 aColor; attribute float aSize; attribute float aAlpha; uniform float uRef; uniform float uPix; varying vec3 vC; varying float vA;' +
        'void main(){ vec4 m = modelViewMatrix * vec4(position,1.0); gl_Position = projectionMatrix * m; gl_PointSize = clamp(aSize * uRef / max(1.0,-m.z), 1.5, 40.0) * uPix; vC = aColor; vA = aAlpha; }',
      fragmentShader: 'varying vec3 vC; varying float vA; void main(){ float d = length(gl_PointCoord - 0.5) * 2.0; if (d > 1.0) discard; gl_FragColor = vec4(vC, vA * (d < 0.55 ? 1.0 : (1.0 - d) * 0.9)); }',
    });
    const puntos = (p, c, s, a) => {
      const g = new THREE.BufferGeometry();
      for (const [k, d, m] of [['position', p, 3], ['aColor', c, 3], ['aSize', s, 1], ['aAlpha', a, 1]]) g.setAttribute(k, new THREE.BufferAttribute(d, m));
      const o = new THREE.Points(g, material()); o.frustumCulled = false; escena.add(o); return o;
    };
    const estrellas = puntos(pos, col, tam, alfa);
    if (v.piel.length) { // la silueta del cerebro
      const m = v.piel.length / 3, tono = v.sector === 'memoria' ? [.82, .6, .45] : [.5, .66, .8], c = new Float32Array(m * 3);
      for (let i = 0; i < m; i++) c.set(tono, i * 3);
      puntos(new Float32Array(v.piel), c, new Float32Array(m).fill(3), new Float32Array(m).fill(.55));
    }
    const lineas = (p, c, opacidad) => {
      const g = new THREE.BufferGeometry();
      g.setAttribute('position', new THREE.BufferAttribute(new Float32Array(p), 3)); g.setAttribute('color', new THREE.BufferAttribute(new Float32Array(c), 3));
      const o = new THREE.LineSegments(g, new THREE.LineBasicMaterial({vertexColors: true, transparent: true, opacity: opacidad, depthWrite: false, blending: THREE.AdditiveBlending}));
      o.frustumCulled = false; escena.add(o); return o;
    };
    const pl = [], cl = [];
    const tenue = v.aristas.length > 1500 ? .16 : .35;
    for (const [a, b] of v.aristas) for (const i of [a, b]) { pl.push(...v.nodos[i].slice(0, 3)); cl.push(col[3 * i], col[3 * i + 1], col[3 * i + 2]); }
    lineas(pl, cl, tenue);
    if (v.huesos) lineas(v.huesos, v.huesos.map((_, i) => [.35, .44, .5][i % 3]), .5);

    // Etiquetas: los hubs de los grupos más grandes y lo elegido; las que se enciman se ocultan (ver `ordenar`).
    const etiqueta = () => { const el = document.createElement('div'); el.className = 'c-etq'; const o = new CSS2DObject(el); o.center.set(.5, 1.4); o.visible = false; escena.add(o); return o; };
    const peso = v.nodos.reduce((m, x) => m.set(x[4], (m.get(x[4]) ?? 0) + 1), new Map());
    const rotulados = v.nodos.map((x, i) => i).filter(i => v.nodos[i][3] === 0 && v.t[i]).sort((a, b) => peso.get(v.nodos[b][4]) - peso.get(v.nodos[a][4])).slice(0, 12)
      .map(i => { const o = etiqueta(); o.element.textContent = corto(v.t[i]); o.position.fromArray(pos, 3 * i); o.visible = true; return {i, o}; });
    const elegida = etiqueta(); elegida.element.classList.add('sel');
    const rotulo = new Map(rotulados.map(r => [r.i, r.o]));
    // Pool para los nodos cercanos a la cámara (la última prioridad, como en el PC).
    const cercanas = Array.from({length: 12}, etiqueta);

    // Encuadre: la nube entera en el ancho del teléfono.
    // Los cerebros se encuadran por su silueta (con pocas notas se cortaría); el cristal, en su propio centro (si no, los
    // agentes de fuera lo descentran); el resto, por su nube.
    const forma = v.piel.length ? v.piel : pos, centro = new THREE.Vector3();
    if (!v.huesos) new THREE.Box3().setFromArray(forma).getCenter(centro);
    let radio = v.huesos ? 170 : 40; for (let i = 0; i < forma.length; i += 3) radio = Math.max(radio, Math.hypot(forma[i] - centro.x, forma[i + 1] - centro.y, forma[i + 2] - centro.z));
    for (let i = 0; v.huesos && i < n; i++) radio = Math.max(radio, Math.hypot(pos[3 * i], pos[3 * i + 1], pos[3 * i + 2]));
    const direccion = {archivos: [0, .85, -.53], memoria: [0, .85, -.53], historial: [0, .8, .6], mcp: [0, .45, .9]}[v.sector];
    const encuadrar = () => {
      const asp = camara.aspect || 1, d = radio * 1.08 / Math.sin(Math.atan(Math.tan(camara.fov * Math.PI / 360) * Math.min(1, asp)));
      control.target.copy(centro); camara.position.fromArray(direccion).normalize().multiplyScalar(d).add(centro);
      control.minDistance = 30; control.maxDistance = d * 2; control.update();
    };
    const medir = () => {
      const w = ui.lienzo.clientWidth, h = ui.lienzo.clientHeight; if (!w || !h) return;
      render.setSize(w, h); rotulos.setSize(w, h); camara.aspect = w / h; camara.updateProjectionMatrix();
      for (const o of escena.children) if (o.material?.uniforms) o.material.uniforms.uRef.value = h * .55;
    };
    medir(); encuadrar();
    const ro = new ResizeObserver(() => { medir(); encuadrar(); }); ro.observe(ui.lienzo);

    const tmp = new THREE.Vector3();
    const enPantalla = i => {
      tmp.fromArray(pos, 3 * i).project(camara);
      if (tmp.z > 1) return null;
      const r = ui.lienzo.getBoundingClientRect();
      return {x: r.left + (tmp.x * .5 + .5) * r.width, y: r.top + (.5 - tmp.y * .5) * r.height};
    };
    const picar = (x, y) => {
      camara.updateMatrixWorld();
      let mejor = -1, punt = RADIO_TOQUE;
      for (let i = 0; i < n; i++) {
        if (!v.t[i]) continue;
        const q = enPantalla(i); if (!q) continue;
        const d = Math.hypot(q.x - x, q.y - y);
        if (d < punt) { punt = d; mejor = i; }
      }
      return mejor;
    };
    // El toque se resuelve en `click`: si la ficha se abriera en `pointerup`, el click que llega después caería sobre el fondo
    // de la hoja y la cerraría. Girar o pellizcar no produce click (o se descarta por la distancia).
    let abajo = null, ultimo = 0;
    const alBajar = e => { abajo = {x: e.clientX, y: e.clientY, t: performance.now()}; };
    const alTocar = e => {
      if (!abajo || Math.hypot(e.clientX - abajo.x, e.clientY - abajo.y) > 10 || performance.now() - abajo.t > 500) return;
      const i = picar(e.clientX, e.clientY);
      if (i >= 0) seleccionar(i);
      else if (performance.now() - ultimo < 350) { marcar(-1); encuadrar(); }
      ultimo = performance.now();
    };
    ui.lienzo.addEventListener('pointerdown', alBajar); ui.lienzo.addEventListener('click', alTocar);

    /** Atenúa todo menos lo elegido y lo que toca con él. */
    const marcar = i => {
      sel = i;
      const cerca = new Set([i]); for (const [a, b] of v.aristas) { if (a === i) cerca.add(b); if (b === i) cerca.add(a); }
      const A = estrellas.geometry.attributes.aAlpha, T = estrellas.geometry.attributes.aSize;
      if (!estrellas.userData.base) estrellas.userData.base = {a: alfa.slice(), t: tam.slice()};
      for (let k = 0; k < n; k++) { A.array[k] = estrellas.userData.base.a[k] * (i < 0 || cerca.has(k) ? 1 : .18); T.array[k] = estrellas.userData.base.t[k] * (k === i ? 2 : 1); }
      A.needsUpdate = T.needsUpdate = true;
      elegida.visible = i >= 0;
      if (i >= 0) { elegida.element.textContent = corto(v.t[i]); elegida.position.fromArray(pos, 3 * i); }
    };

    /** En orden de importancia (elegida, hubs, cercanas a la cámara), cada etiqueta se queda solo si no pisa a otra. */
    const ordenar = () => {
      const puestas = [], vistos = new Set(), max = 14, r = ui.lienzo.getBoundingClientRect(), kc = {n: 0};
      for (const o of [...rotulados.map(x => x.o), elegida, ...cercanas]) o.visible = false;
      let k = 0;
      const dist = new Float32Array(n);
      for (let i = 0; i < n; i++) {
        const dx = pos[3 * i] - camara.position.x, dy = pos[3 * i + 1] - camara.position.y, dz = pos[3 * i + 2] - camara.position.z;
        dist[i] = dx * dx + dy * dy + dz * dz;
      }
      const cerca = Array.from({length: n}, (_, i) => i).sort((a, b) => dist[a] - dist[b]).slice(0, max * 2);
      for (const i of [sel, ...rotulados.map(x => x.i), ...cerca]) {
        if (k >= max || i < 0 || vistos.has(i) || !v.t[i]) continue;
        const q = enPantalla(i);
        if (!q || q.x < r.left - 20 || q.x > r.right + 20 || q.y < r.top - 20 || q.y > r.bottom + 20) continue;
        const t = corto(v.t[i]), ancho = t.length * 7 + 14;
        const caja = [q.x - ancho / 2, q.y - 28, q.x + ancho / 2, q.y - 6];
        if (puestas.some(p => caja[0] < p[2] && caja[2] > p[0] && caja[1] < p[3] && caja[3] > p[1])) continue;
        const o = i === sel ? elegida : rotulo.get(i) ?? cercanas[kc.n++];
        if (!o) continue;
        vistos.add(i); puestas.push(caja); k++;
        if (o.element.textContent !== t) o.element.textContent = t;
        o.position.fromArray(pos, 3 * i); o.visible = true;
      }
    };
    let antes = 0, cuadros = 0;
    const paso = ms => {
      if (ms - antes < 1000 / Q.fps - 2) return;
      const dt = Math.min(.1, (ms - antes) / 1000 || 0); antes = ms; cuadros++;
      control.autoRotate = op.rotar && !op.reducir && sel < 0;
      control.update(dt);
      if (cuadros % 6 === 1) ordenar();
      render.render(escena, camara); rotulos.render(escena, camara);
    };
    render.setAnimationLoop(op.visible ? paso : null);
    return {
      marcar, enPantalla, cuadros: () => cuadros,
      /** Lleva la cámara al nodo elegido en el buscador, conservando el ángulo. */
      ir(i) { const d = camara.position.clone().sub(control.target); control.target.fromArray(pos, 3 * i); camara.position.copy(control.target).add(d.setLength(Math.max(control.minDistance * 3, radio * 1.1))); control.update(); },
      activar: on => render.setAnimationLoop(on ? paso : null),
      quitar() {
        render.setAnimationLoop(null); ro.disconnect(); control.dispose();
        ui.lienzo.removeEventListener('pointerdown', alBajar); ui.lienzo.removeEventListener('click', alTocar);
        escena.traverse(o => { o.geometry?.dispose(); o.material?.dispose(); });
        render.dispose(); render.forceContextLoss(); ui.lienzo.replaceChildren();
      },
    };
  }

  const corto = t => t.length > 28 ? t.slice(0, 27) + '…' : t;

  function item(i) {
    const v = datos, vecinos = [];
    for (const [a, b] of v.aristas) { const j = a === i ? b : b === i ? a : -1; if (j >= 0 && v.t[j] && vecinos.length < 12) vecinos.push({i: j, titulo: v.t[j]}); }
    return {i, sector: v.sector, titulo: v.t[i], id: v.id[i], detalle: v.d[i], fecha: v.m[i], tipo: v.nodos[i][3], grupo: v.grupos[v.nodos[i][4]]?.n ?? '', leer: v.leer, vecinos};
  }

  function seleccionar(i, ir = false) {
    if (!datos || i < 0 || i >= datos.nodos.length) return;
    tres?.marcar(i); if (ir) tres?.ir(i);
    sel = i;
    abrir(item(i));
  }

  function buscar() {
    const q = llano(ui.buscar.value.trim()), casa = t => t && llano(t).includes(q);
    // Primero lo dibujado; después lo que quedó fuera por el tope de nodos.
    const hallados = !q || !datos ? [] : [
      ...datos.t.map((t, i) => i).filter(i => casa(datos.t[i])).map(i => ({titulo: datos.t[i], detalle: datos.d[i] || datos.grupos[datos.nodos[i][4]]?.n || '', ir: () => seleccionar(i, true)})),
      ...(datos.ocultas ?? []).filter(([t]) => casa(t)).map(([titulo, id]) => ({titulo, detalle: `${id} · no dibujada`, ir: () => abrir({i: -1, sector: datos.sector, titulo, id, detalle: id, fecha: 0, tipo: 1, grupo: '', leer: datos.leer, vecinos: []})})),
    ].slice(0, 20);
    ui.resultados.hidden = !q;
    ui.resultados.replaceChildren(...hallados.map(x => {
      const b = document.createElement('button'), nombre = document.createElement('span'), det = document.createElement('small');
      b.type = 'button'; nombre.textContent = x.titulo; det.textContent = x.detalle;
      b.append(nombre, det);
      b.addEventListener('click', () => { ui.resultados.hidden = true; ui.buscar.blur(); x.ir(); });
      return b;
    }));
    if (q && !hallados.length) ui.resultados.textContent = 'Nada con ese título.';
  }
  ui.buscar.addEventListener('input', buscar);

  return {
    /** Entra a un sector (pide los datos) o, con `null`, sale y libera todo. */
    mostrar(s) {
      turno++; clearTimeout(tReintento); quitar(); datos = null; sel = -1; sector = s;
      ui.buscar.value = ''; ui.resultados.hidden = true; ui.info.textContent = '';
      return cargar();
    },
    recargar: () => cargar(),
    configurar(nuevas) {
      const antes = op.calidad;
      Object.assign(op, nuevas);
      if (sector && op.calidad !== antes) { clearTimeout(tReintento); tReintento = setTimeout(cargar, 300); } // cambia el tope de nodos
    },
    visible(v) { op.visible = v; tres?.activar(v); },
    soltar() { tres?.marcar(-1); sel = -1; },
    seleccionar,
    // para las pruebas
    diag: () => ({sector, nodos: datos?.nodos.length ?? 0, visible: !!tres && op.visible, sel, cuadros: tres?.cuadros() ?? 0}),
    elementos: () => datos ? datos.nodos.map((x, i) => ({i, titulo: datos.t[i], id: datos.id[i], tipo: x[3]})) : [],
    enPantalla: i => tres?.enPantalla(i) ?? null,
    get sector() { return sector; },
  };
}
