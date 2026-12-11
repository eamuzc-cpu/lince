/* Visuales v30: lo que Lince ya sabe y ahora se ve en el mapa de Órbitas.
   Palabras que se desprenden, resultado flotante, larga exposición del turno, destello entre sectores,
   cielo según la hora y cámara directora. Con «Reducido» no hay movimiento: solo lo que informa (tarjetas). */

/** Palabras mostrables de una línea de salida: sin marcas de markdown, de 2 a 22 letras, hasta 8. */
export function palabrasDe(texto) {
  return String(texto ?? '').replace(/[`*_#>|[\]]+/g, ' ').split(/\s+/)
    .filter(p => p.length >= 2 && /[\p{L}\p{N}]/u.test(p)).map(p => p.length > 22 ? p.slice(0, 21) + '…' : p).slice(0, 8);
}

/** Tinte del cielo según la hora (0–24): multiplicador RGB muy cercano a 1 (madrugada índigo, atardecer cálido). */
const TINTES = [[0, [.95, .97, 1.03]], [5, [.88, .9, 1.12]], [8, [1, 1, 1]], [17, [1, 1, 1]], [19.5, [1.12, .95, .86]], [21.5, [.95, .97, 1.03]], [24, [.95, .97, 1.03]]];
export function tinteHora(hora) {
  const x = ((hora % 24) + 24) % 24;
  for (let i = 1; i < TINTES.length; i++) {
    const [h1, c1] = TINTES[i], [h0, c0] = TINTES[i - 1];
    if (x <= h1) { const k = (x - h0) / (h1 - h0); return c0.map((v, j) => v + (c1[j] - v) * k); }
  }
  return TINTES[0][1];
}

/** Tipo de una herramienta del agente (Claude, Codex, Gemini…): define el color de su satélite. */
const CATEGORIAS = [
  {id: 'mcp', texto: 'MCP', color: '#EAE6DF', re: /^mcp__/},
  {id: 'otra', texto: 'lista de tareas', color: '#9AA3A6', re: /^todo/i},
  {id: 'editar', texto: 'editar', color: '#E59A38', re: /edit|write|patch|replace|create_file/i},
  {id: 'ejecutar', texto: 'ejecutar', color: '#A98BFF', re: /bash|powershell|shell|exec|run_command|terminal/i},
  {id: 'web', texto: 'web', color: '#5E9BFF', re: /web|fetch|browser/i},
  {id: 'leer', texto: 'leer y buscar', color: '#4CC9B0', re: /read|glob|grep|ls$|list|search|find|view|cat/i},
];
export function categoriaHerramienta(nombre) {
  const n = String(nombre ?? '');
  return CATEGORIAS.find(c => c.re.test(n)) ?? {id: 'otra', texto: 'otra herramienta', color: '#9AA3A6'};
}

/** Primeras `n` líneas con texto de un resultado, sin markdown, cada una de hasta 90 letras. */
export function lineasDe(texto, n = 3) {
  return String(texto ?? '').split('\n').map(l => l.replace(/[`*_#>|]+/g, '').trim()).filter(Boolean).slice(0, n).map(l => l.length > 90 ? l.slice(0, 89) + '…' : l);
}

/**
 * @param ctx {THREE, M, h, scene, camera, renderer, cont, reducir(), nombre(id), color(id), director, abrirOrden(ordenId), aviso(texto)}
 */
export function crearVisuales(ctx) {
  const {THREE, M, h, scene, camera, renderer, cont} = ctx;
  const capa = h('div', {class: 'vis-capa', 'aria-hidden': 'false'}); cont.append(capa);
  const enOrbes = () => M.sector === 'orbes' && !M.vuelo;
  /** 0 sin movimiento, 1 bajo, 2 medio, 3 alto. Bajo deja solo lo que informa (resultado, diff, faro, aura, flechas). */
  const nivel = () => ctx.reducir() ? 0 : M.nivel?.() ?? 3;
  const v1 = new THREE.Vector3(), v2 = new THREE.Vector3(), v3 = new THREE.Vector3();
  const local = id => { const p = M.pantalla(id); if (!p) return null; const r = cont.getBoundingClientRect(); return {x: p.x - r.left, y: p.y - r.top}; };

  /* ---- 1. Palabras que se desprenden: una por agente cada 0,28 s, hasta 24 vivas ---- */
  const colas = new Map(); let tPal = 0, vivas = 0;
  function texto(id, t) {
    if (nivel() < 2) return;
    const c = colas.get(id) ?? []; c.push(...palabrasDe(t)); colas.set(id, c.slice(-12)); // lo atrasado se descarta: importa lo de ahora
  }
  function soltarPalabras(t) {
    if (t - tPal < .28) return; tPal = t;
    for (const [id, c] of colas) {
      if (!c.length) { colas.delete(id); continue; }
      const p = c.shift(), q = enOrbes() && vivas < 24 && local(id);
      if (!q) continue;
      const a = -1.1 + Math.random() * .9, d = 70 + Math.random() * 30;
      const el = h('span', {class: 'vis-pal', text: p}); vivas++;
      el.style.left = q.x + 12 + 'px'; el.style.top = q.y - 6 + 'px'; el.style.color = ctx.color(id);
      el.style.setProperty('--dx', (Math.cos(a) * d).toFixed(0) + 'px'); el.style.setProperty('--dy', (Math.sin(a) * d).toFixed(0) + 'px');
      el.addEventListener('animationend', () => { el.remove(); vivas--; }, {once: true});
      capa.append(el); M.efectos.palabras = (M.efectos.palabras ?? 0) + 1;
    }
  }

  /* ---- 2. Resultado flotante: tarjeta junto al orbe, 7 s (se detiene con el cursor encima); clic abre la orden ---- */
  const tarjetas = [];
  function resultado(id, {ok, texto: tx, orden}) {
    const l = lineasDe(tx); if (!l.length) return;
    while (tarjetas.length >= 3) quitarTarjeta(tarjetas[0]);
    const el = h('button', {type: 'button', class: 'vis-res' + (ok ? '' : ' mal'), title: 'Abrir la orden en el chat'},
      h('b', {text: `${ctx.nombre(id)} · ${ok ? 'resultado' : 'falló'}`}), ...l.map(x => h('span', {text: x})));
    el.style.setProperty('--c', ctx.color(id));
    const tj = {el, id, t0: M.t, pausa: false};
    el.addEventListener('pointerenter', () => { tj.pausa = true; });
    el.addEventListener('pointerleave', () => { tj.pausa = false; tj.t0 = M.t - 4; });
    el.addEventListener('click', () => { quitarTarjeta(tj); ctx.abrirOrden(orden); });
    capa.append(el); tarjetas.push(tj); M.efectos.tarjetas = (M.efectos.tarjetas ?? 0) + 1;
  }
  function quitarTarjeta(tj) { const i = tarjetas.indexOf(tj); if (i >= 0) tarjetas.splice(i, 1); tj.el.remove(); }
  function moverTarjetas(t) {
    let n = 0;
    for (const tj of [...tarjetas]) {
      if (!tj.pausa && t - tj.t0 > 7) { quitarTarjeta(tj); continue; }
      const q = M.sector === 'orbes' && local(tj.id);
      tj.el.hidden = !q; if (!q) continue;
      const w = cont.clientWidth, x = Math.min(q.x + 22, w - 270);
      tj.el.style.left = Math.max(8, x) + 'px'; tj.el.style.top = Math.max(8, q.y - 30 + n * 6) + 'px';
      tj.el.classList.toggle('sale', !tj.pausa && t - tj.t0 > 6.4); n++;
    }
  }

  /* ---- 12. Larga exposición: cada viaje del turno queda como un trazo de luz; al terminar se ofrece guardar la imagen ---- */
  const MAXS = 900, ePos = new Float32Array(MAXS * 6), eCol = new Float32Array(MAXS * 6);
  const eGeo = new THREE.BufferGeometry();
  eGeo.setAttribute('position', new THREE.BufferAttribute(ePos, 3).setUsage(THREE.DynamicDrawUsage));
  eGeo.setAttribute('color', new THREE.BufferAttribute(eCol, 3).setUsage(THREE.DynamicDrawUsage));
  const expo = new THREE.LineSegments(eGeo, new THREE.LineBasicMaterial({vertexColors: true, transparent: true, opacity: .32, blending: THREE.AdditiveBlending, depthWrite: false}));
  expo.frustumCulled = false; expo.visible = false; scene.add(expo);
  let nSeg = 0, nTrazos = 0, aviso = null, capturar = false;
  const cTmp = new THREE.Color();
  /** Un viaje del núcleo al orbe `id` (o de vuelta): una curva de 10 tramos con un arco al azar. */
  function trazo(id, color) {
    if (!M.principal || nivel() < 2) return; // sin larga exposición en gráficos bajos
    M.principal.posMundo(M.principal.nucleo.id, v1); M.principal.posMundo(id, v2);
    if (!v2.lengthSq() && !v1.lengthSq()) return;
    const d = v1.distanceTo(v2); v3.copy(v1).add(v2).multiplyScalar(.5);
    v3.x += (Math.random() - .5) * d * .5; v3.y += d * (.1 + Math.random() * .25); v3.z += (Math.random() - .5) * d * .5;
    cTmp.set(color);
    let px = v1.x, py = v1.y, pz = v1.z;
    for (let i = 1; i <= 10; i++) {
      const k = i / 10, a = (1 - k) ** 2, b = 2 * (1 - k) * k, c = k * k;
      const x = a * v1.x + b * v3.x + c * v2.x, y = a * v1.y + b * v3.y + c * v2.y, z = a * v1.z + b * v3.z + c * v2.z;
      const j = (nSeg % MAXS) * 6;
      ePos.set([px, py, pz, x, y, z], j); eCol.set([cTmp.r, cTmp.g, cTmp.b, cTmp.r, cTmp.g, cTmp.b], j);
      px = x; py = y; pz = z; nSeg++;
    }
    nTrazos++;
    eGeo.setDrawRange(0, Math.min(nSeg, MAXS) * 2);
    eGeo.attributes.position.needsUpdate = eGeo.attributes.color.needsUpdate = true;
    expo.visible = true;
  }
  /** El director empezó un turno: la placa se limpia. */
  function turnoEmpieza() { nSeg = nTrazos = 0; eGeo.setDrawRange(0, 0); expo.visible = false; aviso?.remove(); aviso = null; }
  /** El director terminó: si hubo viajes, la placa queda y se ofrece guardarla. */
  function turnoTermina() {
    if (nTrazos < 3 || aviso) return;
    aviso = h('div', {class: 'vis-expo', role: 'status'}, h('span', {text: `Larga exposición del turno: ${nTrazos} viajes`}),
      h('button', {type: 'button', text: 'Guardar imagen', onclick: () => { capturar = true; }}),
      h('button', {type: 'button', class: 'x', 'aria-label': 'Descartar', text: '×', onclick: () => { aviso?.remove(); aviso = null; }}));
    capa.append(aviso);
  }
  /** Se llama justo después de `renderer.render`: el lienzo aún tiene el cuadro (sin preserveDrawingBuffer). */
  function despuesDeRender() {
    if (!capturar) return; capturar = false;
    const src = renderer.domElement, c = document.createElement('canvas'); c.width = src.width; c.height = src.height;
    const g = c.getContext('2d'); g.fillStyle = '#0B0D0E'; g.fillRect(0, 0, c.width, c.height); g.drawImage(src, 0, 0);
    const f = new Date(), dd = n => String(n).padStart(2, '0');
    const nombre = `lince-turno-${f.getFullYear()}-${dd(f.getMonth() + 1)}-${dd(f.getDate())}-${dd(f.getHours())}${dd(f.getMinutes())}.png`;
    aviso?.remove(); aviso = null;
    // La guarda Lince en Imágenes\Lince; si falla, descarga normal.
    c.toBlob(async png => {
      const r = await fetch(`/api/captura?nombre=${encodeURIComponent(nombre)}`, {method: 'POST', headers: {'content-type': 'image/png'}, body: png}).catch(() => null);
      if (r?.ok) { const {ruta} = await r.json(); M.efectos.capturas = (M.efectos.capturas ?? 0) + 1; ctx.aviso(`Imagen del turno guardada en ${ruta}`); return; }
      h('a', {href: URL.createObjectURL(png), download: nombre}).click(); ctx.aviso('No se pudo guardar en Imágenes\\Lince: se descargó en Descargas.');
    }, 'image/png');
  }

  /* ---- 10. Salto entre vistas (v31): túnel de estrellas que pasan junto a la cámara, el campo de visión se abre,
     los bordes se oscurecen y al llegar hay un destello. Sirve para M.vuelo (sectores) y M.viaje (sistemas). ---- */
  const NW = 420, LARGO = 1600, wPos = new Float32Array(NW * 6), wCol = new Float32Array(NW * 6);
  const nueva = (s, lejos) => { s.a = Math.random() * 6.2832; s.r = 10 + Math.random() ** .7 * 150; s.z = -(lejos ? LARGO * Math.random() : LARGO) - 20; s.c = Math.random(); return s; };
  const wEst = Array.from({length: NW}, () => nueva({}, true));
  const wGeo = new THREE.BufferGeometry();
  wGeo.setAttribute('position', new THREE.BufferAttribute(wPos, 3).setUsage(THREE.DynamicDrawUsage));
  wGeo.setAttribute('color', new THREE.BufferAttribute(wCol, 3).setUsage(THREE.DynamicDrawUsage));
  const warp = new THREE.LineSegments(wGeo, new THREE.LineBasicMaterial({vertexColors: true, transparent: true, opacity: 0, blending: THREE.AdditiveBlending, depthWrite: false, depthTest: false}));
  warp.frustumCulled = false; warp.visible = false; warp.renderOrder = 20; camera.add(warp); if (!camera.parent) scene.add(camera);
  const tunel = h('div', {class: 'vis-tunel', 'aria-hidden': 'true'}), flash = h('div', {class: 'vis-flash', 'aria-hidden': 'true'});
  capa.append(tunel, flash);
  let fovBase = null, tPrev = 0, tLlega = -9, saltando = false;
  function destello(t) {
    const dt = Math.min(.05, Math.max(0, t - tPrev)); tPrev = t;
    const v = M.vuelo ?? M.viaje;
    const nv = nivel();
    if (!v || v.vel === undefined || nv < 2) {
      if (saltando) { saltando = false; tLlega = t; warp.visible = false; tunel.style.opacity = '0'; if (fovBase !== null) { camera.fov = fovBase; camera.updateProjectionMatrix(); fovBase = null; } }
      const f = Math.max(0, 1 - (t - tLlega) / .7); flash.style.opacity = String(nv < 2 ? 0 : f * f * .32); // destello suave: se apaga en curva, no de golpe
      return;
    }
    saltando = true;
    const vel = v.vel, carga = vel > 0 ? 0 : v.carga, fuerza = Math.max(vel, carga * .35); // girando: las estrellas aparecen quietas
    if (fovBase === null) fovBase = camera.fov;
    camera.fov = fovBase + (nv > 2 ? 16 : 7) * vel; camera.updateProjectionMatrix(); // medio: túnel ligero
    const avance = (vel + carga * .03) * 3400 * dt, largo = 2 + vel * 420;
    // Viaje hacia atrás: el túnel corre al revés (las estrellas se alejan y la estela queda del lado de la cámara).
    const sentido = v.atras ? -1 : 1;
    wEst.forEach((s, i) => {
      s.z += avance * sentido;
      if (s.z > -15) nueva(s, false);
      else if (s.z < -LARGO - 20) { nueva(s, false); s.z = -20 - Math.random() * 60; }
      const x = Math.cos(s.a) * s.r, y = Math.sin(s.a) * s.r;
      wPos.set([x, y, s.z, x, y, Math.min(-15, s.z - largo * sentido)], i * 6);
      // punta blanca azulada, cola ámbar que se apaga (con mezcla aditiva el negro no se ve)
      const b = .55 + .45 * s.c, cola = .25 * vel;
      wCol.set([.8 * b, .88 * b, b, cola * .9, cola * .55, cola * .2], i * 6);
    });
    wGeo.attributes.position.needsUpdate = wGeo.attributes.color.needsUpdate = true; wGeo.setDrawRange(0, (nv > 2 ? NW : NW / 3) * 2);
    warp.material.opacity = Math.min(1, fuerza * 1.1); warp.visible = fuerza > .02;
    tunel.style.opacity = String(vel * .9);
    flash.style.opacity = '0';
    if (warp.visible) M.efectos.destello = (M.efectos.destello ?? 0) + 1;
  }

  /* ---- 8. Cielo con la hora real: un tinte apenas perceptible, cada minuto ---- */
  let tCielo = -99;
  function cielo(t) {
    if (t - tCielo < 60 || !M.cielo || nivel() < 2) return; tCielo = t;
    const f = new Date(), [r, g, b] = tinteHora(f.getHours() + f.getMinutes() / 60);
    M.cielo.material.color.setRGB(r, g, b);
  }

  /* ---- 11. Cámara directora: corta sola hacia el agente que está actuando ---- */
  const placa = h('div', {class: 'vis-vivo', hidden: true}, h('i'), h('span'));
  capa.append(placa);
  const dir = {activo: false, t: -9, actual: undefined};
  function candidato() {
    const n = [...(M.principal?.nodos.values() ?? [])].filter(nd => nd.estado === 'trabajando' || nd.estado === 'pensando').sort((a, b) => b.escribio - a.escribio);
    return n[0]?.id ?? (ctx.dirPiensa() ? ctx.director : null);
  }
  const directora = {
    activo: () => dir.activo,
    iniciar() { dir.activo = true; dir.t = -9; dir.actual = undefined; placa.hidden = false; ctx.alDirectora?.(true); if (M.sector !== 'orbes') M.irASector('orbes'); },
    parar() { if (!dir.activo) return; dir.activo = false; placa.hidden = true; M.enfocar(null); ctx.alDirectora?.(false); },
  };
  function dirigir(t) {
    if (!dir.activo || M.sector !== 'orbes' || M.vuelo || t - dir.t < 3.2) return;
    dir.t = t;
    const id = candidato();
    if (id !== dir.actual) { dir.actual = id; M.enfocar(id); M.efectos.cortes = (M.efectos.cortes ?? 0) + 1; }
    placa.querySelector('span').textContent = id ? `en vivo · ${ctx.nombre(id)}` : 'en vivo · todos descansan';
  }

  /* ---- v31 · Huella de herramientas: un satélite por tipo de herramienta usada en la orden; se apagan al terminar ---- */
  const huellas = new Map(); // id → Map(categoría → {el, t})
  function herramienta(id, nombre) {
    if (nivel() < 2) return;
    const cat = categoriaHerramienta(nombre), m = huellas.get(id) ?? new Map();
    let s = m.get(cat.id);
    if (!s) { s = {el: h('i', {class: 'vis-sat', title: cat.texto})}; s.el.style.setProperty('--c', cat.color); capa.append(s.el); m.set(cat.id, s); }
    s.t = M.t; s.el.classList.remove('vis-fuera'); huellas.set(id, m); M.efectos.huellas = (M.efectos.huellas ?? 0) + 1;
  }
  function apagarHuellas(id) {
    const m = huellas.get(id); if (!m) return; huellas.delete(id);
    for (const s of m.values()) { s.el.classList.add('vis-fuera'); setTimeout(() => s.el.remove(), 600); }
  }
  function moverHuellas(t) {
    for (const [id, m] of huellas) {
      const q = enOrbes() && local(id); let i = 0;
      if ([...m.values()].every(s => t - s.t > 25)) { apagarHuellas(id); continue; } // sin uso hace rato: se olvida
      for (const s of m.values()) {
        s.el.hidden = !q; if (!q) continue;
        const R = 20 + i * 7, a = (ctx.reducir() ? 0 : t * (1.5 - i * .18)) + i * 1.9, pop = Math.max(0, 1 - (t - s.t) / .5);
        s.el.style.transform = `translate(${(q.x + Math.cos(a) * R).toFixed(1)}px, ${(q.y + Math.sin(a) * R * .55).toFixed(1)}px) scale(${(1 + pop).toFixed(2)})`;
        i++;
      }
    }
  }

  /* ---- v31 · Diff a la vista: al terminar una orden con cambios, sus archivos con +líneas −líneas junto al orbe ---- */
  const diffs = [];
  function diff(id, cambios) {
    const lista = (cambios?.archivos ?? []).filter(a => a.mas || a.menos).slice(0, 3); if (!lista.length) return;
    const fila = a => h('div', {}, h('span', {text: a.ruta.split('/').pop()}), h('b', {class: 'mas', text: `+${a.mas}`}), h('b', {class: 'menos', text: `−${a.menos}`}));
    const resto = (cambios.archivos.length > 3) ? [h('small', {text: `y ${cambios.archivos.length - 3} más · total +${cambios.mas} −${cambios.menos}`})] : [];
    const el = h('div', {class: 'vis-diff'}, ...lista.map(fila), ...resto);
    capa.append(el); diffs.push({el, id, t0: M.t}); M.efectos.diffs = (M.efectos.diffs ?? 0) + 1;
  }
  function moverDiffs(t) {
    for (const d of [...diffs]) {
      const q = enOrbes() && local(d.id), edad = t - d.t0;
      if (edad > 8) { d.el.remove(); diffs.splice(diffs.indexOf(d), 1); continue; }
      d.el.hidden = !q; if (!q) continue;
      d.el.style.opacity = String(Math.min(1, edad / .3, (8 - edad) / .6));
      d.el.style.transform = `translate(${(q.x + 26).toFixed(0)}px, ${(q.y - 30).toFixed(0)}px)`; // a la derecha y arriba: no tapa la etiqueta
    }
  }

  /* ---- v31 · Faro de permiso: haz vertical sobre quien espera algo de ti (un agente tuyo que necesita ayuda, o un sistema
     con una entrega por revisar).
     Sube 2600 unidades: se ve desde Memoria, Historial y los demás sectores. ---- */
  const texFaro = (() => { const c = document.createElement('canvas'); c.width = 2; c.height = 128; const g = c.getContext('2d'), gr = g.createLinearGradient(0, 128, 0, 0);
    gr.addColorStop(0, 'rgba(255,255,255,1)'); gr.addColorStop(.25, 'rgba(255,255,255,.55)'); gr.addColorStop(1, 'rgba(255,255,255,0)'); g.fillStyle = gr; g.fillRect(0, 0, 2, 128); return new THREE.CanvasTexture(c); })();
  const geoFaro = new THREE.CylinderGeometry(1, 1, 1, 16, 1, true); geoFaro.translate(0, .5, 0);
  const faros = Array.from({length: 6}, () => {
    const mat = r => new THREE.MeshBasicMaterial({map: texFaro, color: 0xE59A38, transparent: true, opacity: 0, blending: THREE.AdditiveBlending, depthWrite: false, side: THREE.DoubleSide});
    const g = new THREE.Group(), nucleo = new THREE.Mesh(geoFaro, mat()), aura = new THREE.Mesh(geoFaro, mat());
    nucleo.scale.set(3.5, 2600, 3.5); aura.scale.set(13, 2600, 13); g.add(nucleo, aura); g.visible = false; scene.add(g); return {g, nucleo, aura};
  });
  function esperanPermiso() {
    const out = [];
    for (const nd of M.principal?.nodos.values() ?? []) if (nd.estado === 'necesita_ayuda' && nd.mesh) out.push(nd.mesh.getWorldPosition(new THREE.Vector3()));
    for (const id of M.hijos?.ids() ?? []) { const s = M.hijos.nodo(id)?.s, c = M.hijos.centro(id); if (c && s?.fase === 'espera') out.push(c.clone()); } // sistemas: solo con una entrega por revisar
    return out;
  }
  function alumbrarFaros(t) {
    const pos = esperanPermiso(), p = ctx.reducir() ? .8 : .65 + .35 * Math.sin(t * 4);
    faros.forEach((f, i) => {
      f.g.visible = i < pos.length; if (!f.g.visible) return;
      f.g.position.copy(pos[i]); f.nucleo.material.opacity = .75 * p; f.aura.material.opacity = .16 * p;
    });
    if (pos.length) M.efectos.faros = pos.length;
  }

  /* ---- v31 · Mensaje ↔ orbe: el chat marca de quién es cada mensaje; aquí se ilumina su orbe ---- */
  const aura = h('i', {class: 'vis-aura', hidden: true}); capa.append(aura);
  let resaltado = null;
  function moverAura(t) {
    const q = resaltado && enOrbes() && local(resaltado);
    aura.hidden = !q; if (!q) return;
    aura.style.setProperty('--c', ctx.color(resaltado));
    aura.style.transform = `translate(${q.x.toFixed(0)}px, ${q.y.toFixed(0)}px) scale(${ctx.reducir() ? 1 : (1 + .08 * Math.sin(t * 6)).toFixed(3)})`;
  }

  /* ---- v31 · Flechas al borde: un sistema trabajando fuera de cámara se señala desde el borde; clic → vuela hasta él ---- */
  const flechas = new Map(); // id → botón
  function trabajando() {
    const out = [];
    if ([...(M.principal?.nodos.values() ?? [])].some(nd => nd.estado === 'trabajando' || nd.estado === 'pensando') || ctx.dirPiensa())
      out.push({id: 'principal', nombre: 'Tu equipo', c: M.principal?.centro?.clone?.() ?? new THREE.Vector3()});
    for (const id of M.hijos?.ids() ?? []) { const nd = M.hijos.nodo(id), c = M.hijos.centro(id); if (c && nd?.s.fase === 'corriendo') out.push({id, nombre: nd.s.nombre ?? id, c: c.clone()}); } // project() modifica el vector
    return out;
  }
  function moverFlechas() {
    const W = cont.clientWidth, H = cont.clientHeight, vistos = new Set(), libre = !M.vuelo && !M.viaje;
    for (const s of libre ? trabajando() : []) {
      const v = s.c.project(camera), atras = v.z > 1;
      if (!atras && Math.abs(v.x) < .95 && Math.abs(v.y) < .95) continue; // se ve: no hace falta flecha
      let dx = v.x * (atras ? -1 : 1), dy = -v.y * (atras ? -1 : 1);
      if (Math.hypot(dx, dy) < 1e-3) dy = 1;
      const k = Math.min((W / 2 - 34) / Math.abs(dx * W / 2 || 1e-6), (H / 2 - 34) / Math.abs(dy * H / 2 || 1e-6));
      const x = W / 2 + dx * W / 2 * k, y = H / 2 + dy * H / 2 * k, ang = Math.atan2(dy * H, dx * W);
      let b = flechas.get(s.id);
      if (!b) { b = h('button', {type: 'button', class: 'vis-flecha'}, h('i'), h('span')); b.addEventListener('click', () => M.verSistema(b.dataset.id)); capa.append(b); flechas.set(s.id, b); }
      b.dataset.id = s.id; b.querySelector('span').textContent = `${s.nombre} · trabajando`; b.setAttribute('aria-label', `Ir a ${s.nombre}, que está trabajando fuera de la vista`);
      b.style.transform = `translate(${x.toFixed(0)}px, ${y.toFixed(0)}px)`; b.style.setProperty('--a', `${ang.toFixed(3)}rad`);
      vistos.add(s.id);
    }
    for (const [id, b] of flechas) if (!vistos.has(id)) { b.remove(); flechas.delete(id); }
    M.efectos.flechas = vistos.size;
  }

  return {
    texto, resultado, trazo, turnoEmpieza, turnoTermina, despuesDeRender, directora, herramienta, apagarHuellas, diff,
    resaltar(id) { resaltado = id ?? null; if (id) M.efectos.resaltes = (M.efectos.resaltes ?? 0) + 1; },
    cuadro(t) { soltarPalabras(t); moverTarjetas(t); destello(t); cielo(t); dirigir(t); moverHuellas(t); moverDiffs(t); alumbrarFaros(t); moverAura(t); moverFlechas(); },
    /** Al cambiar de pestaña: lo de la otra sesión no se queda en pantalla. */
    limpiar() {
      colas.clear(); [...tarjetas].forEach(quitarTarjeta); capa.querySelectorAll('.vis-pal').forEach(e => e.remove()); vivas = 0; turnoEmpieza();
      [...huellas.keys()].forEach(apagarHuellas); diffs.splice(0).forEach(d => d.el.remove()); resaltado = null;
    },
    diagnostico: () => ({palabras: vivas, tarjetas: tarjetas.length, trazos: nTrazos, expo: !!aviso, directora: dir.activo, foco: dir.actual ?? null,
      huellas: [...huellas.values()].reduce((n, m) => n + m.size, 0), diffs: diffs.length, faros: faros.filter(f => f.g.visible).length, flechas: flechas.size}),
  };
}
