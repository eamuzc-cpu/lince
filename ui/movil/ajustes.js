/* Ajustes del teléfono (localStorage) y lo que se deduce de ellos. Sin DOM: se prueba con `node --test`. */
export const FABRICA = Object.freeze({
  vista: '3d', calidad: 3, autoBateria: true, velocidad: 1, etiquetas: 'siempre', tamano: 1, pulsos: true, rotar: true,
  telemetria: 2, ahorroDatos: false, idioma: 'es-CL', enviarVoz: false, vibrar: true, notificar: false,
  avisoCerrada: false, avisarTermino: true, avisarFallo: true, avisarAprobacion: true, avisarPresupuesto: true,
  silencio: false, silencioDesde: 22, silencioHasta: 8,
  movimiento: 'sistema',
});

/** Los avisos que manda el PC (`aviso_movil`) y su interruptor. */
export const TIPOS_AVISO = ['termino', 'fallo', 'aprobacion', 'presupuesto'];

/** Los interruptores por tipo, con los nombres que espera el servicio nativo (`Lince.avisosActivar`). */
export const interruptoresAvisos = a => ({termino: !!a.avisarTermino, fallo: !!a.avisarFallo, aprobacion: !!a.avisarAprobacion, presupuesto: !!a.avisarPresupuesto});

/** ¿La hora (0–23) cae en el horario de silencio? Puede cruzar la medianoche; si empieza y acaba a la misma hora, nunca. */
export const enSilencio = (a, hora) => a.silencio && (a.silencioDesde <= a.silencioHasta ? hora >= a.silencioDesde && hora < a.silencioHasta : hora >= a.silencioDesde || hora < a.silencioHasta);

/** `#aviso=entrega:ab12&sesion=s1` → qué abrir; null si no es un aviso válido. */
export function leerAncla(hash) {
  const p = new URLSearchParams(String(hash ?? '').replace(/^#/, '')), [, clase, id] = /^(entrega|sistema|agente|turno|presupuesto)(?::([\w.-]{1,80}))?$/.exec(p.get('aviso') ?? '') ?? [];
  return clase && (id || clase === 'turno' || clase === 'presupuesto') ? {clase, id, sesion: p.get('sesion')} : null;
}

/** Atajos del lanzador (`#ir=orden|codigo|agentes`) → la pestaña que abren; null si no es uno conocido. */
export function leerAtajo(hash) {
  const ir = new URLSearchParams(String(hash ?? '').replace(/^#/, '')).get('ir');
  const PESTANAS = {orden: 'chat', codigo: 'codigo', agentes: 'agentes'};
  return Object.hasOwn(PESTANAS, ir ?? '') ? PESTANAS[ir] : null;
}

/** Barra de texto del monitor ASCII: `pct` 0–100 en `n` celdas. */
export function barraAscii(pct, n = 12) {
  const llenas = Math.round(Math.max(0, Math.min(100, Number(pct) || 0)) / 100 * n);
  return '█'.repeat(llenas) + '░'.repeat(n - llenas);
}

/** ¿Este tipo de aviso está encendido? Un tipo desconocido no se avisa nunca. */
export const debeAvisarTipo = (a, tipo) => TIPOS_AVISO.includes(tipo) && interruptoresAvisos(a)[tipo];

export const VISTAS = [
  ['3d', '3D global', 'Como el escritorio: el Director al centro y cada agente en su propia órbita inclinada, con pulsos y estelas.'],
  ['plano', '3D plano', 'Las mismas órbitas en un plano, con la cámara en picada. Se lee de un vistazo.'],
  ['2d', '2D plano', 'Anillos concéntricos sin animación continua. Mínimo consumo.'],
];

/** Calidad gráfica 1–5: detalle de esferas, segmentos de anillos, estrellas, resolución, cuadros por segundo y brillos. */
const CALIDAD = [
  {detalle: 0, anillo: 32, estrellas: 0, pr: 1, fps: 20, brillo: false, estela: 2},
  {detalle: 1, anillo: 64, estrellas: 150, pr: 1, fps: 30, brillo: false, estela: 3},
  {detalle: 2, anillo: 96, estrellas: 350, pr: 1.5, fps: 45, brillo: true, estela: 4},
  {detalle: 3, anillo: 128, estrellas: 700, pr: 2, fps: 60, brillo: true, estela: 6},
  {detalle: 4, anillo: 192, estrellas: 1200, pr: 2, fps: 60, brillo: true, estela: 8},
];
/** Caras de una esfera icosaédrica de three con ese `detalle`. */
const caras = d => 20 * (d + 1) ** 2;
/** Parámetros de dibujo y polígonos aproximados (esferas, tubos de las órbitas y halos) para `agentes` orbes. */
export function calidadInfo(nivel, agentes) {
  const c = CALIDAD[Math.max(1, Math.min(5, Math.round(nivel))) - 1];
  // La órbita es un tubo de 4 lados (8 triángulos por segmento); cada halo, 2; el núcleo lleva además una jaula de alambre.
  const nucleo = caras(c.detalle + 1) + 2 + (c.detalle >= 2 ? 2 * 30 : 0);
  const orbe = caras(c.detalle) + 2 + c.anillo * 8;
  return {...c, poligonos: nucleo + agentes * orbe};
}

const TILT = [0.38, -0.62, 0.95, -0.25, 0.7], TWIST = [0.2, -0.5, 0.6, -0.1, 0.35];
const TILT_CRIT = [1.15, -0.85];
/**
 * Una órbita PROPIA por agente (como el escritorio: trabajadores por dentro, críticos por fuera). Radios de 5 a 13 repartidos
 * en partes iguales; en `plano` todas quedan en el plano horizontal.
 */
export function disposicion(agentes, director, plano) {
  const resto = agentes.filter(a => a.id !== director);
  const orden = [...resto.filter(a => !a.critico), ...resto.filter(a => a.critico)];
  const n = orden.length;
  return orden.map((a, i) => {
    const crit = !!a.critico, k = i % 5;
    return {
      id: a.id, r: 5 + (n > 1 ? (i * 8) / (n - 1) : 0), critico: crit,
      tilt: plano ? 0 : crit ? TILT_CRIT[i % 2] : TILT[k], twist: plano ? 0 : (crit ? -1 : 1) * TWIST[k],
      fase: i * 2.39996 + (crit ? 0.8 : 0), periodo: 20 + (5 + (n > 1 ? (i * 8) / (n - 1) : 0) - 5) * 3.5, // más lejos, más lento: de 20 s a 48 s por vuelta
    };
  });
}
export const HORAS = Array.from({length: 24}, (_, i) => i);
const VALIDOS = {
  vista: VISTAS.map(v => v[0]), calidad: [1, 2, 3, 4, 5], etiquetas: ['siempre', 'tocar', 'nunca'], telemetria: [2, 5, 10], idioma: ['es-CL', 'es-ES', 'es-MX', 'es-US', 'en-US'],
  movimiento: ['sistema', 'animado', 'reducido'],
  silencioDesde: HORAS, silencioHasta: HORAS,
};

/** «sistema» sigue la preferencia del teléfono (`sistemaReduce`); los otros dos la ignoran. */
export const reduceMovimiento = (movimiento, sistemaReduce) => movimiento === 'reducido' || (movimiento === 'sistema' && !!sistemaReduce);

/** Lo guardado, sin claves desconocidas ni valores fuera de rango. */
export function normalizar(crudo) {
  const r = {...FABRICA};
  const viejo = crudo && typeof crudo === 'object' ? crudo.vista : null; // ajustes de la v1.1: «auto» y «liviano» ya no existen
  if (viejo === 'liviano') r.calidad = 2;
  for (const [k, v] of Object.entries(crudo && typeof crudo === 'object' ? crudo : {})) {
    if (!(k in FABRICA) || typeof v !== typeof FABRICA[k]) continue;
    if (k === 'calidad' && viejo === 'liviano') continue;
    if (VALIDOS[k] && !VALIDOS[k].includes(v)) continue;
    r[k] = v;
  }
  r.velocidad = Math.max(0, Math.min(3, r.velocidad));
  r.tamano = Math.max(0.8, Math.min(1.5, r.tamano));
  if (!['3d', 'plano', '2d'].includes(r.vista)) r.vista = FABRICA.vista; // «auto»/«liviano» de la v1.1
  return r;
}

/** Con «ahorro de batería» y la opción puesta, cualquier vista pasa a 2D plano. */
export const vistaEfectiva = (vista, ahorroBateria, autoBateria = true) => autoBateria && ahorroBateria ? '2d' : vista;

/** Segundos entre muestras del PC que pide el teléfono (0 = todas). */
export const cadencia = (a, enDatos) => {
  const s = a.ahorroDatos || enDatos ? Math.max(5, a.telemetria) : a.telemetria;
  return s <= 2 ? 0 : s;
};

/** Los mismos agentes que el mapa de escritorio (los activos de la configuración); con `inactivos`, también los apagados. */
export const visibles = (agentes, inactivos) => agentes.filter(a => inactivos || a.activo);
