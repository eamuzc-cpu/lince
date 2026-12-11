/* Un sistema director por chat (pestaña), en la MISMA escena de Órbitas. La primera pestaña es el principal del centro;
   cada pestaña extra tiene su sistema en un anillo cercano (los directores-agente viven más lejos, en `hijos.js`). */
import {crearSistemaSolar} from '/sistema-solar.js';

const AMBAR = 0xE59A38, RADIO = 1500, CLAVE = 'lince.ses-huecos';

/** @param ctx el contexto de `crearSistemaSolar` más {scene} */
export function crearSesiones3d(ctx) {
  const {THREE, M, camera, reducir} = ctx;
  const sistemas = new Map(); // sesión -> {sol, centro, nace, pend, sale}
  const leer = () => { try { return JSON.parse(localStorage.getItem(CLAVE)) ?? {}; } catch { return {}; } };
  /** Cada pestaña conserva su lugar al reabrir Lince (un hueco libre la primera vez). */
  function hueco(id) {
    const h = leer();
    if (h[id] === undefined) { const usados = new Set(Object.values(h)); let i = 0; while (usados.has(i)) i++; h[id] = i; localStorage.setItem(CLAVE, JSON.stringify(h)); }
    return h[id];
  }
  const soltarHueco = id => { const h = leer(); delete h[id]; localStorage.setItem(CLAVE, JSON.stringify(h)); };
  /** Ángulo áureo: los huecos quedan repartidos sin chocar; de 6 en 6 se abre un anillo más afuera. */
  const posicion = i => { const a = i * 2.39996 + .6, r = RADIO + Math.floor(i / 6) * 700; return new THREE.Vector3(Math.cos(a) * r, (i % 2 ? 1 : -1) * 70, Math.sin(a) * r); };

  function crear(o, etiqueta, agentes) {
    const centro = posicion(hueco(o.id));
    const sol = crearSistemaSolar(ctx, {padre: ctx.scene, centro, id: 'ses-' + o.id, color: AMBAR, etiqueta: (a, esDir) => etiqueta(o, a, esDir), agentes});
    const rejilla = new THREE.PolarGridHelper(380, 16, 6, 96, 0x273033, 0x273033); // la misma rejilla que bajo el principal
    rejilla.position.y = -140; rejilla.material.transparent = true; rejilla.material.opacity = .4; sol.grupo.add(rejilla);
    return {sol, centro: sol.centro, nace: null, pend: [], sale: null};
  }

  /** La lista de pestañas manda: crea los sistemas que faltan y apaga los de pestañas cerradas. */
  function sincronizar(lista, principalId, etiqueta, agentes) {
    const ids = new Set(lista.map(o => o.id).filter(id => id !== principalId));
    for (const [id, s] of sistemas) {
      if (ids.has(id) || s.sale !== null) continue;
      soltarHueco(id);
      if (reducir()) { s.sol.destruir(); sistemas.delete(id); } else s.sale = M.t;
    }
    for (const o of lista) {
      if (!ids.has(o.id)) continue;
      const s = sistemas.get(o.id);
      if (s && s.sale === null) continue;
      if (s) s.sol.destruir(); // se cerró y volvió en el mismo instante
      sistemas.set(o.id, crear(o, etiqueta, agentes));
    }
  }

  /** Nacimiento: un destello, se enciende el director y sus agentes salen del núcleo uno tras otro. */
  function nacer(id) {
    const s = sistemas.get(id); if (!s || s.sale !== null || reducir()) return;
    const t0 = M.t + .9; // la cámara ya viene en camino
    s.nace = t0; s.chispa = false;
    s.sol.nucleo.mesh.parent.scale.setScalar(.001);
    s.sol.nucleo.label.style.visibility = 'hidden';
    let i = 0;
    for (const nd of s.sol.nodos.values()) {
      nd.nace = t0 + 1e6; nd.label.style.visibility = 'hidden'; // quieto dentro del núcleo hasta su turno
      s.pend.push({id: nd.id, at: t0 + .9 + i++ * .3});
    }
    M.efectos.sesionNace = (M.efectos.sesionNace ?? 0) + 1;
  }

  /** `activo`: el sistema de la pestaña visible (recibe `vistaActiva`); los demás orbitan en reposo. */
  function cuadro(t, dt, vista, activo, vistaActiva) {
    for (const [id, s] of sistemas) {
      if (s.sale !== null) { // pestaña cerrada: el sistema se apaga y desaparece
        const k = Math.min(1, (t - s.sale) / .7);
        s.sol.grupo.scale.setScalar(Math.max(.001, 1 - k));
        if (k >= 1) { s.sol.destruir(); sistemas.delete(id); }
        continue;
      }
      if (s.nace !== null) {
        const k = Math.min(1, Math.max(0, (t - s.nace) / .9)), e = 1 - (1 - k) ** 3;
        s.sol.nucleo.mesh.parent.scale.setScalar(Math.max(.001, e * (1 + .3 * Math.sin(k * Math.PI))));
        if (k > 0 && !s.chispa) { // destello de ignición
          s.chispa = true; s.sol.nucleo.pulso = t;
          const c = new THREE.Color(AMBAR);
          for (let j = 0; j < 40; j++) { const a = Math.random() * 6.2832, b = Math.acos(2 * Math.random() - 1), v = 60 + Math.random() * 120;
            ctx.mota(s.centro.x, s.centro.y, s.centro.z, v * Math.sin(b) * Math.cos(a), v * Math.cos(b), v * Math.sin(b) * Math.sin(a), c, .7 + Math.random() * .5); }
        }
        if (k > .5) s.sol.nucleo.label.style.visibility = '';
        if (k >= 1 && !s.pend.length) s.nace = null;
      }
      for (let i = s.pend.length - 1; i >= 0; i--) {
        if (t < s.pend[i].at) continue;
        const nd = s.sol.nodos.get(s.pend[i].id);
        if (nd) { nd.label.style.visibility = ''; s.sol.nacer(nd.id); }
        s.pend.splice(i, 1);
      }
      s.sol.cuadro(t, dt, s.sol === activo ? vistaActiva : {vel: vista.vel, foco: null, cuota: () => 0, trabajo: () => 0, atenuado: () => 1,
        piensa: false, ancho: vista.ancho, alto: vista.alto, detalle: camera.position.distanceTo(s.centro) < 1600});
    }
  }

  const vivos = () => [...sistemas].filter(([, s]) => s.sale === null);
  return {
    sincronizar, nacer, cuadro,
    sol: id => { const s = sistemas.get(id); return s && s.sale === null ? s.sol : null; },
    ids: () => vivos().map(([id]) => id),
    centro: id => sistemas.get(id)?.centro ?? null,
    objetivos: () => vivos().flatMap(([, s]) => s.sol.objetivos()),
    idDe: mesh => vivos().find(([, s]) => s.sol.objetivos().includes(mesh))?.[0],
    diagnostico: () => ({sistemas: vivos().length, naciendo: vivos().filter(([, s]) => s.nace !== null).length}),
  };
}
