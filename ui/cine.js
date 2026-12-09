/* Modo cine: pasea la cámara por los sitios vivos de la escena y se detiene al primer toque del usuario.
   Puro: sin DOM ni THREE; `volarA` y `esperar` se inyectan para poder probarlo sin timers. */

const ORDEN = s => (Number.isFinite(Number(s?.orden)) ? Number(s.orden) : 0);

/** Recorre solo los sitios de la escena con la cámara; cualquier toque llama a `parar()`. */
export function crearCine({sitios, volarA, esperar = ms => new Promise(r => setTimeout(r, ms)), pausa = 5000, alTerminar = () => {}}) {
  let activo = false, actualId = null, terminado = true, ultimo = null, turno = 0;

  // Foto de la vuelta: el principal primero, luego los que trabajan (por orden) y al final el resto.
  function recorrido() {
    const todos = (sitios() || []).filter(s => s && s.id != null);
    const vistos = new Set(), limpios = [];
    for (const s of todos) if (!vistos.has(s.id)) { vistos.add(s.id); limpios.push(s); }
    const trabajan = limpios.filter(s => s.trabajando).sort((a, b) => ORDEN(a) - ORDEN(b));
    const descansan = limpios.filter(s => !s.trabajando).sort((a, b) => ORDEN(a) - ORDEN(b));
    const cola = [...trabajan, ...descansan].map(s => s.id).filter(id => id !== 'principal');
    return {
      ids: limpios.some(s => s.id === 'principal') ? ['principal', ...cola] : cola,
      trabajo: new Map(limpios.map(s => [s.id, !!s.trabajando])),
    };
  }

  // Siguiente sitio tras `ultimo`; con uno solo se queda ahí y nunca repite dos veces seguidas.
  function siguiente(ids) {
    if (ids.length <= 1) return ids[0] ?? null;
    return ids[(ids.indexOf(ultimo) + 1) % ids.length];
  }

  function parar() {
    const estaba = !terminado;
    activo = false; actualId = null; turno++;
    if (!estaba) return;
    terminado = true;
    alTerminar();
  }

  async function bucle(mi) {
    const vivo = () => activo && mi === turno;
    while (vivo()) {
      const {ids, trabajo} = recorrido();
      const id = siguiente(ids);
      if (id == null) { parar(); return; }
      ultimo = id; actualId = id;
      try {
        await volarA(id);
        if (!vivo()) return;
        await esperar(trabajo.get(id) ? pausa : pausa * 0.6);
      } catch { parar(); return; }
      if (!vivo()) return;
    }
  }

  function iniciar() {
    if (activo) return;
    activo = true; terminado = false; ultimo = null; actualId = null;
    bucle(++turno);
  }

  return {iniciar, parar, activo: () => activo, actual: () => actualId};
}
