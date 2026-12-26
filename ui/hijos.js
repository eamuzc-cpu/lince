/* Los sistemas hijos, en la MISMA escena de Órbitas que el principal (v26) y dibujados con la misma función. Antes de
   lanzarlos son un planeta estéril; después, un sistema completo enlazado con el principal. */
import {crearSistemaSolar} from '/sistema-solar.js';
import {crearNave} from '/lanzamiento.js';
import {crearSondas} from '/sonda.js';

const FASES = {propuesto: 'por lanzar', corriendo: 'trabajando', listo: 'listo', pausado: 'en pausa', interrumpido: 'interrumpido',
  espera: 'espera tu aprobación', cumplido: 'cumplido', rechazado: 'rechazado', apagado: 'apagado', error: 'error', archivado: 'archivado'};
const COLOR_HIJO = 0x7C4DFF, BRILLO_HIJO = 0xcbb8ff;
/* El Hubble (abre el Estudio de video) rodea el sistema por fuera de todo: la nave (86 + 20), el agente más lejano con su tamaño
   máximo (17) y, en altura, las rocas en espera (hasta 17, ver `asteroides.js`). Si cambian esas órbitas, `importados.mjs` avisa. */
const HUBBLE = {vel: .1, cuerpo: 16, alto: 50};
const radioHubble = n => Math.max(106, ...[...(n.sol?.nodos.values() ?? [])].map(nd => nd.r + 17)) + HUBBLE.cuerpo + 8;
/** El agente del Estudio de un sistema («estudio-beta» → «beta»), o null si no lo usa. */
const agenteEstudio = s => s.importado?.mcp?.find(m => m.startsWith('estudio-'))?.slice(8) ?? null;
const TENUE = new Set(['pausado', 'interrumpido', 'apagado', 'cumplido', 'rechazado']);
const PALETA = ['#2CE6F5', '#4A8DFF', '#9AD17B', '#E0C36B', '#C89BE0', '#4CC9B0'];
const DETALLE = 1600; // más lejos que esto, LOD: solo el núcleo con su nombre
/* Entrega por ver: pendiente de tu decisión, o una ronda programada aprobada sola que no has abierto.
   Cada ronda deja una `proxima` distinta, así que esa es su marca de «vista» (la guarda `disco` en agentes.js). */
const CLAVE_VISTA = id => `lince.entregaVista.${id}`;
const porVer = s => !!s && (s.fase === 'espera' ||
  (s.fase === 'cumplido' && s.auto_aprobar && !!s.entrega && localStorage.getItem(CLAVE_VISTA(s.id)) !== String(s.proxima)));

/**
 * @param ctx el mismo contexto de `crearSistemaSolar` más {scene, elegir(id), colorModelo(id), nombreModelo(id), verArchivados()}
 */
export function crearHijos(ctx) {
  const {THREE, CSS2DObject, camera, h, M, reducir} = ctx;
  const grupo = new THREE.Group(); ctx.scene.add(grupo);
  const hijos = new Map(), pulsos = [], EJE_Z = new THREE.Vector3(0, 0, 1);
  let sondas = null; // geometrías compartidas de la sonda
  const esfera = new THREE.SphereGeometry(1, 24, 16);
  const v = new THREE.Vector3();

  // Cada subagente con su color propio (varios suelen usar el mismo modelo, y el color del modelo suele ser claro).
  const colorDe = (_, i) => PALETA[i % PALETA.length];
  /** La nave que lo creó se queda como luna-enlace. */
  function lunaEnlace(id) {
    const {nave, glow} = crearNave(THREE), raiz = new THREE.Group();
    raiz.add(nave.root); nave.root.scale.setScalar(14); nave.root.position.set(0, 0, 0); nave.root.quaternion.identity();
    nave.root.visible = true;
    // Cada sistema, su nave de otro color: el id da un giro de tono «al azar» pero fijo (no cambia al recargar).
    const giro = [...id].reduce((h, c) => Math.imul(h ^ c.charCodeAt(0), 16777619) >>> 0, 2166136261) / 2 ** 32, hsl = {};
    const vistos = new Set();
    nave.root.traverse(o => { for (const m of [o.material].flat()) if (m?.color && !vistos.has(m)) {
      vistos.add(m); m.color.getHSL(hsl);
      if (hsl.s > .25) m.color.setHSL((hsl.h + giro) % 1, Math.max(hsl.s, .7), hsl.l); // solo los acentos; el casco oscuro queda igual
    } });
    raiz.userData.giro = giro;
    return {raiz,
      cuadro(t, quieto) {
        const a = quieto ? 2.2 : 2.2 - t * .18;
        raiz.position.set(Math.cos(a) * 86, 26 + Math.sin(a) * 18, Math.sin(a) * 86);
        raiz.rotation.y = -a - Math.PI / 2;
        if (!quieto) nave.rotor.rotation.x = t * 2.1;
      },
      liberar() { raiz.traverse(o => { o.geometry?.dispose(); for (const m of [o.material].flat()) m?.dispose(); }); glow.dispose(); raiz.removeFromParent(); }};
  }

  /** Pone o quita el Hubble según el sistema tenga o no el MCP del Estudio. */
  function hubbleAlDia(n, s) {
    const agente = ctx.estudio ? agenteEstudio(s) : null; // en el teléfono no: el Estudio solo se abre en este PC
    if (n.hubble?.agente === agente || (!n.hubble && !agente)) return;
    quitarHubble(n);
    if (!agente) return;
    const raiz = (sondas ??= crearSondas(THREE)).hubble();
    const toque = new THREE.Mesh(new THREE.SphereGeometry(HUBBLE.cuerpo, 12, 8), new THREE.MeshBasicMaterial({visible: false}));
    toque.userData.estudio = agente;
    const el = h('button', {class: 'hubble-et', type: 'button', text: 'Estudio', title: `Abrir el Estudio de video de ${s.nombre}`}), lab = new CSS2DObject(el);
    el.addEventListener('click', () => ctx.estudio(agente));
    lab.position.set(0, HUBBLE.cuerpo + 1, 0); lab.center.set(.5, 1);
    const eje = new THREE.Group(); eje.add(raiz, toque, lab); (n.sol ?? n.esteril).grupo.add(eje);
    n.hubble = {agente, eje, raiz, toque, el, a: [...s.id].reduce((x, c) => x + c.charCodeAt(0), 0) % 63 / 10};
    n.hubble.r = radioHubble(n); moverHubble(n, 0);
  }
  function moverHubble(n, dt) {
    const b = n.hubble; if (!reducir()) b.a += dt * HUBBLE.vel;
    b.r += (radioHubble(n) - b.r) * (reducir() ? 1 : Math.min(1, dt * 6)); // equipo nuevo: se aparta antes de que el agente llegue a su órbita
    b.eje.position.set(Math.cos(b.a) * b.r, HUBBLE.alto, Math.sin(b.a) * b.r);
    b.raiz.rotation.set(-.3, -b.a, .35); // la boca hacia donde avanza, algo levantada
  }
  function quitarHubble(n) {
    const b = n.hubble; if (!b) return;
    b.el.remove(); b.toque.geometry.dispose(); b.toque.material.dispose(); b.eje.removeFromParent(); n.hubble = null; // el modelo es compartido
  }

  function etiqueta(s, sub, esDir) {
    const nombre = esDir ? s.nombre : sub.nombre, modelo = ctx.nombreModelo(esDir ? s.modelo : sub.modelo);
    const b = h('button', {class: 'nodo3d hijo' + (esDir ? ' dir' : ''), id: `nb-${s.id}-${esDir ? 'dir' : sub.id}`, type: 'button', title: `${nombre} · ${modelo} · clic: ficha y modelo`},
      h('span', {class: 'nn', text: nombre}), h('span', {class: 'nm', text: modelo}), h('span', {class: 'ne', text: esDir ? FASES[s.fase] ?? s.fase : 'descansando'}));
    b.style.setProperty('--c', esDir ? '#7C4DFF' : sub.color);
    b.addEventListener('click', () => ctx.ficha(s.id, esDir ? null : sub.id));
    return b;
  }

  /** El planeta estéril: gris, sin brillo, ya en su sitio. */
  function planeta(s, centro) {
    const g = new THREE.Group(); g.position.copy(centro); grupo.add(g);
    const mesh = new THREE.Mesh(new THREE.SphereGeometry(20, 32, 24), new THREE.MeshStandardMaterial({color: 0x4b5358, roughness: 1, metalness: 0}));
    const el = etiqueta(s, null, true), lab = new CSS2DObject(h('div', {class: 'nodo3d-r'}, el));
    lab.position.set(0, 32, 0); lab.center.set(.5, 1);
    g.add(mesh, lab);
    return {grupo: g, mesh, label: el, destruir() { el.parentElement?.remove(); mesh.geometry.dispose(); mesh.material.dispose(); g.removeFromParent(); }};
  }

  /** Los MCP de un sistema importado: lunas pequeñas junto a su director que destellan al usarse. */
  function lunas(nombres, sol) {
    return nombres.map((nombre, i) => {
      const m = new THREE.Mesh(new THREE.OctahedronGeometry(4.5), new THREE.MeshBasicMaterial({color: 0x4CC9B0, transparent: true, opacity: .85}));
      const el = h('div', {class: 'mcp-luna', text: nombre}), lab = new CSS2DObject(el);
      lab.position.set(0, -9, 0); m.add(lab); sol.grupo.add(m);
      return {nombre, mesh: m, el, a: i / nombres.length * 6.2832, flash: -9};
    });
  }

  function crear(s, centro) {
    const n = {s, centro, sol: null, esteril: null, enlace: null, lunas: [], aviso: null, sale: null};
    if (s.fase === 'propuesto') { n.esteril = planeta(s, centro); return n; }
    n.sol = crearSistemaSolar(ctx, {padre: grupo, centro, id: `sis-${s.id}`, color: COLOR_HIJO, brillo: BRILLO_HIJO, escMin: .72,
      agentes: s.equipo.map((e, i) => ({...e, color: colorDe(e, i), critico: false})), etiqueta: (a, esDir) => etiqueta(s, a, esDir)}); // `a` trae nombre, modelo y color (también los que se añaden luego)
    n.lunas = lunas(s.importado?.mcp ?? [], n.sol);
    // Nebulosa (v27): nubes tenues de su color detrás del sistema, legibles de lejos. Solo de calidad media para arriba.
    n.neb = [[0, 0, 0, 1000, .17], [-300, -50, 200, 700, .11], [330, 40, -240, 620, .1]].map(([x, y, z, e, o], i) => {
      const sp = ctx.halo(COLOR_HIJO, e, o); sp.position.set(x, y, z); sp.renderOrder = -5; sp.userData = {o, i}; n.sol.grupo.add(sp); return sp;
    });
    // La misma rejilla polar que bajo el principal.
    const rejilla = new THREE.PolarGridHelper(380, 16, 6, 96, 0x273033, 0x273033);
    rejilla.position.y = -140; rejilla.material.transparent = true; rejilla.material.opacity = .4; n.sol.grupo.add(rejilla);
    n.firma = firma(s);
    // Enlace con el principal: línea punteada tenue (la nave-luna se añade con el lanzamiento).
    const geo = new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(), centro.clone()]);
    n.enlace = new THREE.Line(geo, new THREE.LineDashedMaterial({color: COLOR_HIJO, dashSize: 18, gapSize: 16, transparent: true, opacity: .28, depthWrite: false}));
    n.enlace.computeLineDistances(); grupo.add(n.enlace);
    n.nave = lunaEnlace(s.id); n.sol.grupo.add(n.nave.raiz); n.nave.cuadro(M.t, reducir());
    return n;
  }
  const firma = s => s.equipo.map(e => `${e.id}:${e.modelo}`).join('|') + '#' + (s.importado?.mcp ?? []).join(',');

  function destruir(n) {
    ctx.asteroides?.quitar(`h-${n.s.id}`); quitarHubble(n);
    n.esteril?.destruir();
    if (n.sol) { for (const l of n.lunas) l.el.remove(); n.sol.destruir(); }
    n.nave?.liberar?.();
    if (n.enlace) { n.enlace.geometry.dispose(); n.enlace.material.dispose(); n.enlace.removeFromParent(); }
  }

  /** Un MCP nuevo o quitado: la luna quitada se va y la nueva se forma (partículas que convergen mientras crece). */
  function mcpEnVivo(n, s) {
    const nombres = s.importado?.mcp ?? [], tenia = new Set(n.lunas.map(l => l.nombre));
    for (const l of n.lunas.filter(x => !nombres.includes(x.nombre))) { l.el.remove(); l.mesh.geometry.dispose(); l.mesh.material.dispose(); l.mesh.removeFromParent(); }
    n.lunas = n.lunas.filter(l => nombres.includes(l.nombre));
    const nuevas = lunas(nombres.filter(x => !tenia.has(x)), n.sol);
    nuevas.forEach((l, i) => {
      l.a = (n.lunas.length + i) * 1.1 + .5; l.nace = reducir() ? undefined : M.t; l.el.hidden = !n.detalle;
      if (reducir()) return;
      const c = new THREE.Color(0x4CC9B0), x = n.centro.x + Math.cos(l.a) * 68, y = n.centro.y, z = n.centro.z + Math.sin(l.a) * 68;
      for (let j = 0; j < 16; j++) { // un anillo de motas que se cierra sobre el lugar de la luna
        const q = j / 16 * 6.2832 + Math.random() * .3, r = 55 + Math.random() * 25;
        ctx.mota(x + Math.cos(q) * r, y + (Math.random() - .5) * 30, z + Math.sin(q) * r, -Math.cos(q) * r * 2.4, 0, -Math.sin(q) * r * 2.4, c, 1.1);
      }
    });
    n.lunas.push(...nuevas);
    M.efectos.mcpNuevo = (M.efectos.mcpNuevo ?? 0) + nuevas.length;
  }

  /** Cambios de equipo en vivo: nace el nuevo, sale el quitado y un cambio de modelo cambia su color. */
  function reconformar(n, s) {
    const antes = new Set(n.sol.nodos.keys()), ahora = new Set(s.equipo.map(e => e.id));
    for (const id of antes) if (!ahora.has(id)) n.sol.quitar(id);
    s.equipo.forEach((e, i) => {
      if (!antes.has(e.id)) { n.sol.agregar({...e, color: colorDe(e, i), critico: false}); return; }
      n.sol.recolorear(e.id, colorDe(e, i));
      const nm = n.sol.nodos.get(e.id)?.label.querySelector('.nm');
      if (nm) nm.textContent = ctx.nombreModelo(e.modelo);
    });
  }

  function pintarEstado(n, s) {
    hubbleAlDia(n, s);
    const el = (n.sol?.nucleo.label ?? n.esteril.label);
    el.querySelector('.ne').textContent = FASES[s.fase] ?? s.fase;
    el.querySelector('.nm').textContent = ctx.nombreModelo(s.modelo);
    el.dataset.e = s.fase;
    el.classList.toggle('atencion', s.fase === 'espera' || s.fase === 'error');
    if (!n.sol) return;
    const tenue = TENUE.has(s.fase) || s.fase === 'archivado';
    n.sol.nodos.forEach(nd => { nd.apagado = tenue; });
    const color = s.fase === 'archivado' ? 0x4A5256 : s.fase === 'error' ? 0xD9534F : COLOR_HIJO;
    n.sol.nucleo.mesh.material.color?.setHex(color);
    n.sol.nucleo.halo.material.color.setHex(color);
    n.sol.nucleo.brillo.visible = s.fase !== 'archivado';
    n.sol.nucleo.jaulas.forEach((j, i) => { j.material.color.setHex(color); j.material.opacity = (i ? .15 : .35) * (tenue ? .35 : 1); });
    // Espera tu aprobación: un aro ámbar alrededor del núcleo.
    if (s.fase === 'espera' && !n.aviso) {
      const pts = Array.from({length: 96}, (_, i) => new THREE.Vector3(Math.cos(i / 96 * 6.2832) * 56, 0, Math.sin(i / 96 * 6.2832) * 56));
      n.aviso = new THREE.LineLoop(new THREE.BufferGeometry().setFromPoints(pts), new THREE.LineBasicMaterial({color: 0xE59A38}));
      n.sol.grupo.add(n.aviso);
    } else if (s.fase !== 'espera' && n.aviso) { n.aviso.geometry.dispose(); n.aviso.material.dispose(); n.aviso.removeFromParent(); n.aviso = null; }
    if (n.enlace) n.enlace.visible = s.fase !== 'archivado';
  }

  /** La lista del servidor manda: crea, transforma y retira sistemas. */
  function actualizar(lista) {
    const vistos = new Set();
    for (const s of lista) {
      if (!s.pos || (s.fase === 'archivado' && !ctx.verArchivados())) continue;
      vistos.add(s.id);
      const centro = new THREE.Vector3(...s.pos);
      let n = hijos.get(s.id);
      const nacido = s.fase !== 'propuesto';
      if (n && nacido !== !!n.sol && !n.reservado) { destruir(n); n = null; }
      if (n && !n.reservado && n.centro.distanceTo(centro) > 1) { destruir(n); n = null; } // cambió de lugar (entró o salió de un grupo)
      if (!n) { n = crear(s, centro); hijos.set(s.id, n); }
      else if (n.sol && n.firma !== firma(s)) {
        if (n.firma.split('#')[1] !== firma(s).split('#')[1]) {
          if (n.firma.split('#')[0] === firma(s).split('#')[0]) { mcpEnVivo(n, s); n.firma = firma(s); } // solo cambió el MCP: la luna se condensa
          else { destruir(n); n = crear(s, centro); hijos.set(s.id, n); }
        } else { reconformar(n, s); n.firma = firma(s); }
      }
      const faseAntes = n.s.fase;
      n.s = s; n.sale = null;
      pintarEstado(n, s);
      // Al arrancar una ronda, una orden de ida; al entregar (espera), la sonda Voyager con el informe.
      if (faseAntes !== s.fase && n.enlace && (s.fase === 'corriendo' || porVer(s))) pulsoEnlace(s.id, s.fase === 'corriendo');
    }
    // Eliminado: el sistema se apaga y desaparece.
    for (const [id, n] of hijos) if (!vistos.has(id) && n.sale === null) { if (reducir()) { destruir(n); hijos.delete(id); } else n.sale = M.t; }
  }

  /** Un paquete de luz por la línea de enlace: orden (principal → hijo) o reporte (hijo → principal). */
  function pulsoEnlace(id, ida) {
    const n = hijos.get(id); if (!n || reducir() || pulsos.length > 24) return;
    // Una sonda entre el principal y la nave-satélite del hijo (que la envía o la recibe).
    // Ida: la mini-nave de la orden. Vuelta: una sonda tipo Voyager con el paquete de información (su entrega), más lenta.
    const fab = (sondas ??= crearSondas(THREE)), m = ida ? fab.nueva(0xE59A38) : fab.voyager(new THREE.Color().setHSL((.51 + (n.nave?.raiz.userData.giro ?? 0)) % 1, .8, .55)); // baliza del color de su nave
    m.scale.setScalar(3.2); grupo.add(m);
    const sat = n.nave ? n.centro.clone().add(n.nave.raiz.position) : n.centro;
    // La Voyager no se pierde en el director: entra en órbita a su alrededor (por el lado del que viene) y ahí espera tu revisión.
    const ang = Math.atan2(sat.z, sat.x), orbita = ida ? null : {id, ang};
    const de = ida ? new THREE.Vector3() : sat, a = ida ? sat : posOrbita(ang, ordenOrbita(id), M.t + 5);
    m.quaternion.setFromUnitVectors(EJE_Z, a.clone().sub(de).normalize());
    pulsos.push({m, de, a, t0: M.t, dur: ida ? 1.6 : 5, arco: ida ? 0 : de.distanceTo(a) * .12, orbita});
    if (!ida) M.efectos.voyager = (M.efectos.voyager ?? 0) + 1;
    M.efectos.enlace = (M.efectos.enlace ?? 0) + 1;
  }

  /* Sondas en órbita: una Voyager por cada entrega por revisar, girando alrededor de tu director. Clic → el disco con el informe.
     `ang` es el ángulo de entrada; la órbita avanza con el tiempo desde `t0`. */
  const orbitando = new Map(); // id → {m, ang, t0}
  // Por dentro del agente más cercano (su órbita empieza en 110): así se ven al mirar al director. Núcleo: radio 20.
  const R_ORBITA = 62, VEL_ORBITA = .3;
  const ordenOrbita = id => { const ids = [...orbitando.keys()]; const i = ids.indexOf(id); return i < 0 ? ids.length : i; };
  const posOrbita = (ang, i, t, t0 = t) => {
    const a = ang + (reducir() ? 0 : (t - t0) * VEL_ORBITA), r = R_ORBITA + Math.min(i, 4) * 10;
    return new THREE.Vector3(Math.cos(a) * r, 14 + Math.min(i, 4) * 6 + (reducir() ? 0 : Math.sin(a * 2) * 5), Math.sin(a) * r);
  };
  function voyagerDe(id) {
    const n = hijos.get(id), fab = (sondas ??= crearSondas(THREE));
    const m = fab.voyager(new THREE.Color().setHSL((.51 + (n?.nave?.raiz.userData.giro ?? 0)) % 1, .8, .55));
    return m;
  }
  /** Deja en órbita la sonda `m` (o una nueva) para la entrega de `id`. */
  function ponerEnOrbita(id, m = null, ang = Math.random() * 6.283) {
    if (orbitando.has(id)) { if (m) { m.traverse(o => o.material?.dispose()); m.removeFromParent(); } return; }
    m ??= voyagerDe(id);
    // Esfera invisible para el clic: la sonda es de alambre y casi no tiene superficie que tocar.
    const toque = new THREE.Mesh(new THREE.SphereGeometry(9, 8, 6), new THREE.MeshBasicMaterial({visible: false}));
    toque.userData.entrega = id; m.add(toque);
    if (!m.parent) grupo.add(m);
    orbitando.set(id, {m, ang, t0: M.t, toque});
  }
  function quitarDeOrbita(id) {
    const o = orbitando.get(id); if (!o) return;
    o.toque.geometry.dispose(); o.m.traverse(x => x.material?.dispose()); o.m.removeFromParent(); orbitando.delete(id);
  }
  /** Las sondas en órbita siguen a las entregas por ver: una por cada «espera» (se va al decidirla) y una por cada
      ronda programada que se aprobó sola y aún no abriste (se va al abrir su disco). */
  function sincronizarOrbitas() {
    for (const id of [...orbitando.keys()]) if (!porVer(hijos.get(id)?.s)) quitarDeOrbita(id);
    for (const [id, n] of hijos) if (porVer(n.s) && n.sale === null && !orbitando.has(id) && !pulsos.some(p => p.orbita?.id === id)) ponerEnOrbita(id);
  }

  /** `sistema_ev`: lo que pasa dentro (órdenes, resultados, estados y herramientas). */
  function evento({id, ev}) {
    const n = hijos.get(id); if (!n?.sol) return;
    const sub = x => n.sol.nodos.get(x);
    if (ev.t === 'orden') { const nd = sub(ev.para); if (nd) { nd.vuelo++; n.sol.pulso(ev.para, nd.color, false); } }
    else if (ev.t === 'resultado') { const nd = sub(ev.de); if (nd) { nd.vuelo = Math.max(0, nd.vuelo - 1); n.sol.pulso(ev.de, nd.color, true, '', ev.ok === false); } }
    else if (ev.t === 'estado') {
      const nd = sub(ev.agente); if (!nd) return;
      nd.estado = ev.estado;
      nd.label.querySelector('.ne').textContent = ev.estado === 'inactivo' || ev.estado === 'listo' ? 'descansando' : ev.estado.replace('_', ' ');
    } else if (ev.t === 'herramienta') {
      n.sol.escribe(ev.agente);
      const mcp = /^mcp__(.+?)__/.exec(ev.nombre ?? '')?.[1];
      const luna = mcp && n.lunas.find(l => l.nombre.replace(/[^A-Za-z0-9_-]/g, '_') === mcp);
      if (luna) { luna.flash = M.t; M.efectos.mcpHijo = (M.efectos.mcpHijo ?? 0) + 1; }
    }
  }

  function cuadro(t, dt, vista) {
    for (const [id, n] of hijos) {
      if (n.sale !== null) {
        const k = Math.min(1, (t - n.sale) / .7), obj = n.sol?.grupo ?? n.esteril.grupo;
        obj.scale.setScalar(Math.max(.001, 1 - k));
        if (n.enlace) n.enlace.material.opacity = .28 * (1 - k);
        if (k >= 1) { destruir(n); hijos.delete(id); }
        continue;
      }
      const d = camera.position.distanceTo(n.centro), detalle = d < DETALLE;
      if (n.hubble) { // no estorba al lanzamiento: aparece cuando la nave ya quedó en su órbita
        n.hubble.eje.visible = !n.reservado && n.nave?.raiz.visible !== false; n.hubble.el.hidden = !detalle;
        moverHubble(n, dt * vista.vel);
      }
      if (!n.sol) { if (!reducir()) n.esteril.mesh.rotation.y += dt * .05; continue; }
      if (detalle !== n.detalle) {
        n.detalle = detalle;
        n.sol.nodos.forEach(nd => nd.label.classList.toggle('lod', !detalle));
        for (const l of n.lunas) l.el.hidden = !detalle;
      }
      const nebulosa = (M.calidadEscena?.() ?? 3) >= 3, viva = TENUE.has(n.s.fase) || n.s.fase === 'archivado' ? .35 : 1;
      for (const sp of n.neb) { // respira muy despacio (con «Reducido», quieta)
        sp.visible = nebulosa;
        if (nebulosa) sp.material.opacity = sp.userData.o * viva * (reducir() ? 1 : 1 + .14 * Math.sin(t * .5 + sp.userData.i * 2.1));
      }
      const piensa = n.s.fase === 'corriendo';
      const ordenes = n.s.ordenes_sub ?? {}, tope = Math.max(1, ...Object.values(ordenes)); // trabajo de esta tarea entre sus puestos
      n.sol.cuadro(t, dt, {vel: vista.vel, foco: null, cuota: () => 0, trabajo: id => (ordenes[id] ?? 0) / tope, atenuado: () => TENUE.has(n.s.fase) ? .3 : 1, piensa, ancho: vista.ancho, alto: vista.alto, detalle});
      // «Trabajando»: el sistema late.
      if (piensa && !reducir()) n.sol.nucleo.halo.scale.setScalar(170 * (1 + .08 * Math.sin(t * 3)));
      for (const l of n.lunas) {
        if (!reducir()) l.a += dt * .25 * vista.vel;
        l.mesh.position.set(Math.cos(l.a) * 68, Math.sin(l.a * 2) * 10, Math.sin(l.a) * 68);
        const f = Math.max(0, 1 - (t - l.flash) / .8);
        const forma = l.nace === undefined ? 1 : Math.min(1, (t - l.nace) / 1.2), crece = 1 - (1 - forma) ** 3; // 0 → 1 al condensarse
        if (forma >= 1) l.nace = undefined;
        l.mesh.scale.setScalar(Math.max(.001, (1 + f * 1.8) * crece));
      }
      n.nave?.cuadro(t, reducir());
      // Rocas del sistema: su espera por la carpeta y los puestos que esperan turno (los hijos no tienen otra cola).
      const esperan = (s => (s.en_cola ? 1 : 0) + [...n.sol.nodos.values()].filter(nd => nd.estado === 'esperando').length)(n.s);
      ctx.asteroides?.fijar(`h-${id}`, {centro: n.centro, n: (M.calidadEscena?.() ?? 3) >= 2 ? esperan : 0, color: COLOR_HIJO, radio: 270});
    }
    for (let i = pulsos.length - 1; i >= 0; i--) {
      const p = pulsos[i], k = Math.min(1, (t - p.t0) / (p.dur ?? 1.6));
      p.m.position.lerpVectors(p.de, p.a, k * k * (3 - 2 * k));
      if (p.arco) p.m.position.y += Math.sin(Math.PI * k) * p.arco; // la Voyager sube en arco
      const b = p.m.userData.baliza; if (b) b.visible = Math.sin(t * 9) > 0; // baliza que parpadea
      p.m.scale.setScalar(Math.min(14, Math.max(3, camera.position.distanceTo(p.m.position) / 300)));
      if (k < 1) continue;
      pulsos.splice(i, 1);
      // Llegó con una entrega aún pendiente: se queda en órbita (sigue el mismo ángulo, sin salto).
      if (p.orbita && porVer(hijos.get(p.orbita.id)?.s)) ponerEnOrbita(p.orbita.id, p.m, p.orbita.ang);
      else { p.m.traverse(o => o.material?.dispose()); p.m.removeFromParent(); }
    }
    sincronizarOrbitas();
    let i = 0;
    const director = grupo.getWorldPosition(new THREE.Vector3());
    for (const [, o] of orbitando) {
      const pos = posOrbita(o.ang, i++, t, o.t0);
      o.m.position.copy(pos);
      o.m.lookAt(director); // la antena parabólica apunta a tu director, como la Voyager a la Tierra
      const b = o.m.userData.baliza; if (b) b.visible = reducir() || Math.sin(t * 5) > 0;
      o.m.scale.setScalar(Math.min(8, Math.max(2.4, camera.position.distanceTo(pos) / 320)));
    }
    M.efectos.orbitando = orbitando.size;
  }

  return {
    grupo, actualizar, evento, cuadro, pulsoEnlace,
    /** Las esferas de clic de las sondas en órbita (cada una con `userData.entrega` = id del sistema). */
    sondasEnOrbita: () => [...orbitando.values()].map(o => o.toque),
    /** Las esferas de clic de los Hubble a la vista (`userData.estudio` = agente del Estudio). */
    hubbles: () => [...hijos.values()].flatMap(n => n.hubble?.eje.visible ? [n.hubble.toque] : []),
    /** Mientras se anima su creación, sigue siendo el planeta estéril. */
    reservar(id, si = true) { const n = hijos.get(id); if (n) n.reservado = si; },
    /** La cápsula llegó: el planeta se convierte en el director y nacen sus subagentes. */
    nacerSistema(id, {sinLuna = false} = {}) {
      const n = hijos.get(id); if (!n?.reservado) return;
      n.reservado = false;
      if (n.sol || n.s.fase === 'propuesto') return;
      destruir(n);
      const m = crear(n.s, n.centro); hijos.set(id, m); pintarEstado(m, m.s);
      if (sinLuna) m.nave.raiz.visible = false; // la nave del lanzamiento sigue en pantalla: no mostrar dos
      for (const sub of m.sol.nodos.keys()) m.sol.nacer(sub);
    },
    /** Al acabar el lanzamiento, su nave pasa a ser la luna-enlace del sistema. */
    mostrarLuna(id) { const n = hijos.get(id); if (n?.nave) n.nave.raiz.visible = true; },
    ids: () => [...hijos.keys()].filter(id => hijos.get(id).sale === null),
    nodo: id => hijos.get(id),
    centro: id => hijos.get(id)?.centro ?? null,
    objetivos: () => [...hijos.values()].flatMap(n => n.sol ? n.sol.objetivos() : [n.esteril.mesh]),
    idDe: mesh => [...hijos].find(([, n]) => n.sol ? n.sol.objetivos().includes(mesh) : n.esteril.mesh === mesh)?.[0],
    /** El subagente de ese orbe (null: su director, el núcleo). */
    subDe: (id, mesh) => [...(hijos.get(id)?.sol?.nodos ?? [])].find(([, nd]) => nd.mesh === mesh)?.[0] ?? null,
    /** Dónde está ahora un orbe del sistema (su director si `sub` es null), para que la cámara lo siga. */
    posOrbe: (id, sub, out) => { const sol = hijos.get(id)?.sol; return sol ? sol.posMundo(sub ?? `sis-${id}`, out) : null; },
    diagnostico: () => ({sistemas: hijos.size, nacidos: [...hijos.values()].filter(n => n.sol).length,
      subs: [...hijos.values()].reduce((a, n) => a + (n.sol?.nodos.size ?? 0), 0), mcp: [...hijos.values()].reduce((a, n) => a + n.lunas.length, 0), pulsos: pulsos.length}),
  };
}
