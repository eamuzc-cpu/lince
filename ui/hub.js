// Hub Matrix: el equipo dibujado como terminal (100×36 celdas) con un personaje pixel art por modelo.
// Lo usan el PC (módulo «Hub») y el móvil (pestaña «Hub»). `crearMotor` no toca el DOM: recibe eventos y entrega celdas.
export const W = 100, H = 36, WV = 49; // WV: ancho del cuadro vertical (teléfono de pie); su alto depende de cuántos agentes hay
const TRABAJA = new Set(['pensando', 'trabajando', 'esperando', 'necesita_ayuda']);
const QUIETO = new Set(['espera', 'duerme', 'listo']);
export const PAL = {O: '#D97757', K: '#141413', k: '#8A4A33', Y: '#E8C547', R: '#E26D5A', L: '#C9D6DC', l: '#6FA8DC', C: '#4CC9B0', c: '#2F8F7E', S: '#8E999C',
  B: '#4D6BFE', v: '#A9B8FF', w: '#BFE3FF', b: '#4285F4', p: '#9B72CB', r: '#D96570', x: '#EA4335', y: '#FBBC04', u: '#34A853',
  m: '#1783FF', s: '#F2F2F2', t: '#E73562', T: '#FF8A5B', z: '#E6E8EA', P: '#4C6FFF', W: '#2BB5C9', V: '#9BE7F0', D: '#E8C547', d: '#9A7A1C', g: '#5B6366', h: '#3A4245',
  N: '#76B900', n: '#4E7A00', e: '#141413', E: '#EAFFD0', '1': '#FFD800', '2': '#FFAF00', '3': '#FF8205', '4': '#FA500F', '5': '#E10500',
  A: '#EDE6D6', a: '#B7AE9B', M: '#0668E1', Q: '#615CED', q: '#9C98FF'};
export const GRIS_ROBOT = {...PAL, N: '#8E999C', n: '#5B6366'};
export const COLOR = {opus: '#D97757', haiku: '#D97757', sonnet: '#D97757', hydrogen: '#8E999C', gemini: '#6FA8DC', deepseek: '#4D6BFE',
  nemotron: '#76B900', mistral: '#FF8205', llama: '#0668E1', qwen: '#7B76F5',
  kimi: '#1783FF', minimax: '#E73562', glm: '#C9CDD2', step: '#4C6FFF', laguna: '#2BB5C9', hermes: '#C9A227', generico: '#3BCB64'};
const FONDO = '#020805', VERDE = '#3BCB64', CLARO = '#EAE6DF', APAGADO = '#5B6366', OSCURO = '#3A4245';

/** Qué personaje le toca a un agente según su modelo. */
export function tipoDe(a) {
  const s = `${a?.id ?? ''} ${a?.modelo ?? ''} ${a?.nombre ?? ''}`.toLowerCase();
  for (const [re, t] of [[/haiku/, 'haiku'], [/hydrogen/, 'hydrogen'], [/gemini|gemma/, 'gemini'], [/deepseek/, 'deepseek'], [/nemotron|nvidia/, 'nemotron'],
    [/mistral|devstral|codestral|magistral/, 'mistral'], [/llama|\bmeta\b/, 'llama'], [/qwen/, 'qwen'],
    [/kimi|moonshot/, 'kimi'], [/minimax/, 'minimax'], [/glm|z-ai|zhipu/, 'glm'], [/stepfun|\bstep[ -]?\d/, 'step'], [/laguna|poolside/, 'laguna'], [/hermes/, 'hermes'],
    [/claude|sonnet|opus/, 'sonnet']]) if (re.test(s)) return t;
  return 'generico';
}

const corto = (s, n) => { s = String(s ?? '').replace(/[\u0000-\u001f\u007f-\u009f\s]+/g, ' ').trim(); return s.length > n ? s.slice(0, n - 1) + '…' : s; };

/* ---------- lienzo de celdas [carácter, color, fondo] ---------- */
function lienzo(w = W, h = H) {
  const g = Array.from({length: h}, () => Array.from({length: w}, () => [' ', OSCURO, null]));
  return {
    g, w, h,
    put(x, y, s, c, b) {
      x = Math.round(x); y = Math.round(y); if (y < 0 || y >= h) return;
      const t = [...String(s)];
      for (let i = 0; i < t.length; i++) { const xx = x + i; if (xx >= 0 && xx < w) g[y][xx] = [t[i], c, b ?? null]; }
    },
    glitch(semilla) {
      let s = semilla % 233280; const rnd = () => (s = (s * 9301 + 49297) % 233280) / 233280;
      for (let n = 0; n < 7; n++) {
        const r = g[1 + Math.floor(rnd() * (h - 4))], d = rnd() < 0.5 ? 1 : 2;
        for (let k = 0; k < d; k++) r.unshift(r.pop());
        for (let i = 0; i < 6; i++) { const x = Math.floor(rnd() * w); r[x] = ['01#%'[Math.floor(rnd() * 4)], VERDE, r[x][2]]; }
      }
    },
  };
}

/* ---------- pixel art con medios bloques (2 píxeles por celda) ---------- */
function sprite(L, x, y, filas, pal) {
  for (let r = 0; r < filas.length; r += 2) {
    const a = filas[r], b = filas[r + 1] || '';
    for (let i = 0; i < a.length; i++) {
      const p = a[i], q = b[i] || '.';
      if (p === '.' && q === '.') continue;
      if (p === '.') L.put(x + i, y + r / 2, '▄', pal[q]);
      else if (q === '.' || q === p) L.put(x + i, y + r / 2, q === p ? '█' : '▀', pal[p]);
      else L.put(x + i, y + r / 2, '▀', pal[p], pal[q]);
    }
  }
}
function rejilla(W2, H2) {
  const g = Array.from({length: H2}, () => Array(W2).fill('.'));
  const set = (x, y, c) => { if (x >= 0 && x < W2 && y >= 0 && y < H2) g[y][x] = c; };
  const rect = (x, y, w, h, c) => { for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) set(x + i, y + j, c); };
  return {set, rect, filas: () => g.map(r => r.join(''))};
}
function clawd(o) {
  const R = rejilla(16, 12), oy = o.oy;
  if (o.corona) { R.set(3, oy, 'Y'); R.set(5, oy, 'Y'); R.set(6, oy, 'Y'); R.set(8, oy, 'Y'); R.rect(3, oy + 1, 6, 1, 'Y'); R.set(5, oy + 1, 'R'); R.set(6, oy + 1, 'R'); }
  R.rect(3, oy + 2, 6, 1, 'O'); R.rect(2, oy + 3, 8, 5, 'O');
  const dx = o.ojos === 'i' ? -1 : o.ojos === 'd' ? 1 : 0, ey = o.ojos === 'a' ? oy + 3 : oy + 4;
  R.set(3 + dx, ey, o.ojos === 'c' ? 'k' : 'K'); R.set(8 + dx, ey, o.ojos === 'c' ? 'k' : 'K');
  if (o.brazos === 'arriba' || o.brazos === 'izq') { R.set(1, oy + 4, 'O'); R.set(0, oy + 3, 'O'); } else R.rect(0, oy + 5, 2, 1, 'O');
  if (o.brazos === 'arriba' || o.brazos === 'der') { R.set(10, oy + 4, 'O'); R.set(11, oy + 3, 'O'); } else R.rect(10, oy + 5, 2, 1, 'O');
  for (const px of (o.paso ? [2, 4, 7, 9] : [3, 5, 6, 8])) R.rect(px, oy + 8, 1, Math.min(2, 12 - oy - 8), 'O');
  if (o.lupa) { const ly = o.lupaY; R.rect(13, ly, 3, 1, 'L'); R.rect(13, ly + 2, 3, 1, 'L'); R.set(13, ly + 1, 'L'); R.set(15, ly + 1, 'L'); R.set(14, ly + 1, 'l'); R.set(12, ly + 3, 'L'); }
  if (o.laptop) { R.rect(12, oy + 4, 4, 3, o.pantalla ? 'C' : 'c'); R.rect(11, oy + 7, 5, 1, 'S'); }
  return R.filas();
}
function arco(oy, gris) { // Antigravity (Gemini): un arco que flota; en gris, Hydrogen en espera
  const R = rejilla(16, 12), cx = 6.5, cy = 6 + oy;
  for (let y = 0; y < 12; y++) for (let x = 0; x < 14; x++) {
    const dx = x - cx, dy = y - cy, d = Math.hypot(dx, dy * 1.15);
    const pata = y > cy && y <= cy + 4 && (x <= 2 || x >= 11);
    if (!(pata || (y <= cy && d >= 3.2 && d <= 6.8))) continue;
    const ang = Math.atan2(-Math.max(0, -dy) - 0.01, dx); // 0 a la derecha, -π a la izquierda
    R.set(x, y, gris ? (x < 7 ? 'g' : 'h') : ang < -2.4 ? 'b' : ang < -1.57 ? 'x' : ang < -0.75 ? 'y' : 'u');
  }
  return R.filas();
}
function ballena(f, chorro) {
  const R = rejilla(16, 12), oy = f % 2;
  if (chorro) { const k = f % 3; R.set(4, 1 - Math.min(1, k) + oy, 'w'); R.set(6, 1 - Math.min(1, k) + oy, 'w'); R.set(5, 2 + oy, 'w'); if (k === 2) { R.set(3, oy, 'w'); R.set(7, oy, 'w'); } }
  R.rect(4, 3 + oy, 6, 1, 'B'); R.rect(2, 4 + oy, 10, 1, 'B'); R.rect(1, 5 + oy, 12, 1, 'B'); R.rect(0, 6 + oy, 13, 1, 'B');
  R.rect(1, 7 + oy, 6, 1, 'v'); R.rect(7, 7 + oy, 4, 1, 'B'); R.rect(2, 8 + oy, 6, 1, 'v'); R.rect(8, 8 + oy, 2, 1, 'B');
  R.set(3, 5 + oy, 'K');
  if (f % 4 < 2) { R.rect(12, 4 + oy, 2, 1, 'B'); R.rect(13, 3 + oy, 2, 1, 'B'); R.set(15, 2 + oy, 'B'); }
  else { R.rect(12, 6 + oy, 2, 1, 'B'); R.rect(13, 5 + oy, 2, 1, 'B'); R.set(15, 5 + oy, 'B'); }
  return R.filas();
}
function robot(act, k, cerrado) { // Nemotron (y, en gris, cualquier modelo sin personaje propio)
  const R = rejilla(16, 12);
  R.set(7, 0, act && k % 2 ? 'Y' : 'n'); R.set(7, 1, 'n');
  R.rect(3, 2, 10, 6, 'N'); R.rect(4, 3, 8, 3, 'e');
  if (cerrado) R.rect(5, 4, 6, 1, 'n');
  else { const p = act ? [5, 6, 7, 8, 9, 10, 9, 8, 7, 6][k % 10] : 7; R.set(p, 4, 'E'); R.set(p + 1, 4, 'E'); }
  R.rect(5, 8, 6, 2, 'n');
  if (act) { R.set(3, 8 + (k % 2), 'n'); R.set(12, 9 - (k % 2), 'n'); } else { R.set(4, 9, 'n'); R.set(11, 9, 'n'); }
  R.rect(5, 10, 2, 1, 'n'); R.rect(9, 10, 2, 1, 'n');
  return R.filas();
}
function mistral(act, k) {
  const R = rejilla(16, 12), M = ['X...X', 'XX.XX', 'XXXXX', 'X.X.X', 'X...X'];
  M.forEach((fila, r) => [...fila].forEach((ch, c) => { if (ch === 'X') R.rect(c * 3, 1 + r * 2 - (act && (k + c) % 5 === 0 ? 1 : 0), 3, 2, String(r + 1)); }));
  return R.filas();
}
function llama(act, k, parp) {
  const R = rejilla(16, 12), hy = act && k % 2 ? 0 : 1;
  R.set(2, hy, 'a'); R.set(4, hy, 'a');
  R.rect(1, hy + 1, 5, 2, 'A'); R.set(0, hy + 2, 'A');
  R.set(2, hy + 1, parp ? 'a' : 'K');
  R.rect(3, hy + 3, 3, 6 - (hy + 3), 'A'); R.rect(3, 5, 3, 1, 'M');
  R.rect(3, 6, 11, 3, 'A'); R.set(14, 6, 'A');
  for (const px of (act && k % 2 ? [4, 6, 11, 13] : [3, 5, 10, 12])) R.rect(px, 9, 1, 2, 'a');
  return R.filas();
}
function qwen(act, k, parp) {
  const R = rejilla(16, 12), anchos = [[5, 6], [4, 8], [3, 10], [2, 12], [2, 12], [2, 12], [2, 12], [3, 10], [4, 8], [5, 6]];
  anchos.forEach(([x, w], i) => R.rect(x, i + 1, w, 1, 'Q'));
  if (act) { const lado = k % 4 < 2 ? 2 : 9; for (let y = 2; y <= 9; y++) R.rect(Math.max(lado, anchos[y - 1][0]), y, 3, 1, 'q'); }
  R.set(5, 5, parp ? 'q' : 'K'); R.set(10, 5, parp ? 'q' : 'K');
  R.set(7, 7, 'q'); R.set(8, 7, 'q');
  return R.filas();
}
/* Logos simples para el resto de modelos: un dibujo fijo que sube y baja al trabajar, o una animación propia. */
function dibujo(filas, oy = 1, x0 = 1) {
  const R = rejilla(16, 12);
  filas.forEach((f, y) => [...f].forEach((c, x) => { if (c !== '.') R.set(x0 + x, y + oy, c); }));
  return R.filas();
}
const LUNA = ['.....mmmm..', '...mmmm....', '..mmm.....s', '.mmm.......', '.mmm.......', '.mmm.....s.', '.mmmm......', '..mmmmm..mm', '...mmmmmmm.', '.....mmmm..'];
const ZETA = ['zzzzzzzzzz', 'zzzzzzzzzz', '......zzz.', '.....zzz..', '....zzz...', '...zzz....', '..zzz.....', '.zzz......', 'zzzzzzzzzz', 'zzzzzzzzzz'];
const ALA = ['..........DD', '........DDDD', '......DDDDDD', '....DDDDDDDd', '..DDDDDDDdd.', 'DDDDDDDdd...', '..DDDDd.....', '....Dd......'];
function barras(act, k) { // MiniMax: ecualizador
  const R = rejilla(16, 12), alto = [4, 7, 9, 6, 8, 5];
  alto.forEach((a, i) => { const h = act ? 3 + ((a + k * (i + 1)) % 7) : a; R.rect(1 + i * 2, 11 - h, 1, h, i % 2 ? 'T' : 't'); });
  return R.filas();
}
function escalera(act, k) { // StepFun: escalones y alguien que sube
  const R = rejilla(16, 12);
  for (let e = 0; e < 5; e++) R.rect(2 + e * 2, 10 - e * 2, 12 - e * 2, 2, 'P');
  if (act) { const e = k % 4; R.rect(3 + e * 2, 8 - e * 2, 1, 2, 's'); }
  return R.filas();
}
function olas(act, k) { // Poolside: olas que avanzan
  const R = rejilla(16, 12), d = act ? k : 0;
  for (const [y0, c] of [[3, 'V'], [6, 'W'], [9, 'W']]) for (let x = 0; x < 14; x++) R.set(x, y0 + Math.round(Math.sin((x + d * 2) / 2.2) * 1.2), c);
  return R.filas();
}/** Las filas del personaje para un instante. `accion`: piensa, reparte, vigila, celebra, lee, escribe, prueba, critica, informa, espera. */
export function figura(tipo, accion, k, t) {
  const act = !QUIETO.has(accion), parp = (t % 34) < 2;
  const mira = ['i', 'n', 'd', 'n'][Math.floor(t / 8) % 4];
  switch (tipo) {
    case 'opus': return clawd({corona: true, oy: accion === 'celebra' && k % 2 ? 0 : 1,
      ojos: parp ? 'c' : accion === 'piensa' ? 'a' : accion === 'vigila' ? ['i', 'n', 'd', 'n'][Math.floor(t / 6) % 4] : accion === 'espera' ? mira : 'n',
      brazos: accion === 'reparte' ? (k % 2 ? 'izq' : 'der') : accion === 'celebra' ? 'arriba' : 'abajo', paso: accion === 'reparte' ? k % 2 : 0});
    case 'haiku': return clawd({oy: accion === 'informa' && k % 2 ? 0 : 1, ojos: parp ? 'c' : accion === 'lee' ? (k % 4 < 2 ? 'd' : 'n') : accion === 'espera' ? mira : 'n',
      brazos: accion === 'lee' ? 'der' : accion === 'informa' ? 'arriba' : 'abajo', lupa: accion === 'lee', lupaY: 3 + (k % 2)});
    case 'sonnet': return clawd({oy: accion === 'informa' && k % 2 ? 0 : 1, ojos: parp ? 'c' : act ? 'd' : mira,
      brazos: act ? (k % 2 ? 'der' : 'abajo') : 'abajo', laptop: true, pantalla: act ? k % 2 : 0});
    case 'gemini': return arco(act ? k % 2 : Math.floor(t / 10) % 2, false);
    case 'hydrogen': return arco(act ? k % 2 : 1, !act);
    case 'deepseek': return ballena(act ? k : Math.floor(t / 12), act);
    case 'nemotron': case 'generico': return robot(act, k, parp);
    case 'mistral': return mistral(act, k);
    case 'llama': return llama(act, k, parp);
    case 'qwen': return qwen(act, k, parp);
    case 'kimi': return dibujo(LUNA, act ? k % 2 : 1, 2);
    case 'glm': return dibujo(ZETA, act ? k % 2 : 1, 2);
    case 'hermes': return dibujo(ALA, act ? (k % 2 ? 1 : 3) : 2, 1);
    case 'minimax': return barras(act, k);
    case 'step': return escalera(act, k);
    case 'laguna': return olas(act, k);
  }
  return [];
}

/** Todos los cuadros fijos (sin parpadeo) para lince-ver: «tipo:acción:paso» → filas. */
export function figuras() {
  const fig = {};
  for (const tipo of Object.keys(COLOR)) for (const acc of ['espera', 'lee', 'escribe', 'prueba', 'critica', 'piensa', 'reparte', 'vigila', 'celebra']) for (let k = 0; k < 4; k++) fig[`${tipo}:${acc}:${k}`] = figura(tipo, acc, k, 5);
  return {pal: PAL, gris: GRIS_ROBOT, fig};
}

/* ---------- pistas y paquetes ---------- */
function ruta(pts) {
  const out = [];
  for (let i = 0; i < pts.length - 1; i++) {
    let [x, y] = pts[i]; const [x2, y2] = pts[i + 1], dx = Math.sign(x2 - x), dy = Math.sign(y2 - y);
    while (x !== x2 || y !== y2) { out.push([x, y]); x += dx; y += dy; }
  }
  out.push(pts[pts.length - 1]); return out;
}
function traza(L, p, c) {
  const ESQ = {RD: '┐', RU: '┘', LD: '┌', LU: '└', DR: '└', DL: '┘', UR: '┌', UL: '┐'};
  const dir = (a, b) => b[0] > a[0] ? 'R' : b[0] < a[0] ? 'L' : b[1] > a[1] ? 'D' : 'U';
  for (let i = 0; i < p.length; i++) {
    const a = p[i - 1], b = p[i + 1], din = a ? dir(a, p[i]) : b ? dir(p[i], b) : 'D', dout = b ? dir(p[i], b) : din;
    L.put(p[i][0], p[i][1], din === dout ? (din === 'R' || din === 'L' ? '─' : '│') : ESQ[din + dout], c);
  }
}
function paquete(L, p, pos, c, alReves) {
  const n = p.length, i = Math.min(n - 1, Math.floor(pos));
  for (let k = 3; k >= 0; k--) {
    const j = i - k; if (j < 0) continue;
    const q = alReves ? p[n - 1 - j] : p[j];
    L.put(q[0], q[1], k ? ((i + k) % 2 ? '1' : '0') : '●', k ? (k === 1 ? c : APAGADO) : CLARO);
  }
}
function panel(L, x, y, w, h, nombre, c, activo) {
  L.put(x, y, (' ' + nombre).slice(0, w - 4).padEnd(w, ' '), FONDO, activo ? c : '#2E3538');
  L.put(x + w - 3, y, activo ? '●' : '○', FONDO, activo ? c : '#2E3538');
  for (let r = 1; r < h - 1; r++) L.put(x, y + r, '│' + ' '.repeat(w - 2) + '│', '#2E3538');
  L.put(x, y + h - 1, '└' + '─'.repeat(w - 2) + '┘', '#2E3538');
}
function lluvia(L, t, nivel) {
  const S = '01<>{}/=+*#$%&';
  for (let x = 1; x < L.w; x += 3) {
    const vel = (0.25 + (x * 7 % 5) * 0.08) * (0.6 + nivel), cab = Math.floor((t * vel + x * 13) % 48);
    for (let j = 0; j < 10; j++) {
      const y = cab - j; if (y < 1 || y > L.h - 4) continue;
      L.put(x, y, S[(x * 3 + y * 7 + Math.floor(t / 3)) % S.length], j === 0 ? '#CFFFD8' : j < 3 ? VERDE : j < 6 ? '#1F7A3A' : '#0F3D1D');
    }
  }
}

/** Qué hace el personaje según el estado del agente y su modelo. */
export function accionDe(tipo, estado) {
  if (!TRABAJA.has(estado)) return 'espera';
  return {haiku: 'lee', sonnet: 'escribe', deepseek: 'prueba', gemini: 'critica', hydrogen: 'critica'}[tipo] ?? 'escribe';
}

/* ---------- motor: guarda lo que pasa en la sesión y dibuja un cuadro ---------- */
export function crearMotor() {
  let t = 0, agentes = [], director = {id: '', nombre: 'Director', modelo: ''}, sesion = '';
  let est = new Map(), textos = new Map(), vuelos = [], destellos = new Map(), log = {s: '', t: 0}, linea = '', glitch = -99, reparte = -99, celebra = -99, ayuda = null;
  const nombre = id => id === director.id ? 'director' : (agentes.find(a => a.id === id)?.nombre ?? id ?? '').toLowerCase();
  const decir = (id, s) => textos.set(id, {s: corto(s, 40), t});
  const anotar = s => { log = {s: corto('› ' + s, W - 2), t}; };
  const m = {
    get t() { return t; },
    tick() { t++; },
    equipo(lista, dirId, nombreSesion) {
      director = lista.find(a => a.id === dirId) ?? {id: dirId ?? '', nombre: 'Director', modelo: ''};
      agentes = lista.filter(a => a.id !== dirId && a.activo !== false);
      if (nombreSesion !== undefined) sesion = nombreSesion;
    },
    /** Al cambiar de sesión: se olvida lo anterior y se parte de los estados que ya se saben. */
    reiniciar(estados, nombreSesion) {
      est = new Map(estados ?? []); textos = new Map(); vuelos = []; destellos = new Map(); log = {s: '', t}; linea = ''; ayuda = null;
      if (nombreSesion !== undefined) sesion = nombreSesion;
    },
    /** `vivo`: el evento acaba de pasar (no viene del historial); solo entonces hay paquetes y destellos. */
    evento(e, vivo) {
      switch (e?.t) {
        case 'historial': if (e.completo) m.reiniciar(); break;
        case 'estado':
          est.set(e.agente, e.estado);
          if (e.estado === 'necesita_ayuda') ayuda = {id: e.agente, t};
          else if (ayuda?.id === e.agente) ayuda = null;
          if (e.estado === 'fallo') decir(e.agente, 'falló ✖');
          else if (e.estado === 'pensando') decir(e.agente, 'pensando');
          break;
        case 'orden':
          decir(e.para, e.texto);
          anotar(`${nombre(e.de ?? director.id)} → ${nombre(e.para)}: ${e.texto}`);
          if (vivo) { if (t - reparte > 20) glitch = t; reparte = t; vuelos.push({id: e.para, sale: true, t0: t}); }
          break;
        case 'resultado':
          decir(e.de, `${e.ok ? 'listo ✔' : 'falló ✖'} ${e.resumen ?? ''}`);
          anotar(`${nombre(e.de)} ${e.ok ? '✔' : '✖'} ${e.resumen ?? ''}`);
          if (vivo) vuelos.push({id: e.de, sale: false, t0: t});
          break;
        case 'herramienta':
          decir(e.agente, `${e.nombre} ${String(e.detalle ?? '').split(/[\\/]/).pop()}`);
          anotar(`${nombre(e.agente)} ${e.nombre} ${e.detalle ?? ''}`);
          break;
        case 'chat':
          if (e.de === 'director' && e.texto) { linea = corto(e.texto, W); if (!e.ordenes?.length && vivo) celebra = t; }
          else if (e.de === 'usuario' && e.texto) linea = corto('tú: ' + e.texto, W);
          break;
      }
    },
    /** `vertical`: para un teléfono de pie, 49 columnas; el director arriba y los agentes de a dos hacia abajo. */
    cuadro(vertical = false) {
      const k = Math.floor(t / 4), giro = '|/-\\'[t % 4];
      // shortcut: hasta 16 subagentes; con más, se muestran primero los que trabajan.
      const vis = agentes.length > 16 ? [...agentes].sort((a, b) => TRABAJA.has(est.get(b.id)) - TRABAJA.has(est.get(a.id))).slice(0, 16) : agentes;
      const A = !vertical && vis.length <= 6, grilla = !vertical && vis.length > 8; // grilla: más de 8, en filas de 4 bajo el director
      const filas = Math.max(1, Math.ceil(vis.length / (vertical ? 2 : 4)));
      const ww = vertical ? WV : W, hh = vertical ? 14 + filas * 10 : grilla ? 15 + filas * 10 : H, L = lienzo(ww, hh);
      const G = vertical ? {w: 23, h: 10, dir: {x: 12, y: 1, w: 25, h: 9}} : grilla ? {w: 23, h: 10, dir: {x: 37, y: 1, w: 25, h: 9}} : A ? {xs: [0, 33, 66], w: 33, h: 8, top: 1, bot: 24, dir: {x: 38, y: 11, w: 25, h: 11}} : {xs: [0, 25, 50, 75], w: 24, h: 10, top: 1, bot: 22, dir: {x: 38, y: 12, w: 25, h: 9}};
      const D = G.dir, cx = D.x + 12;
      const nTop = Math.ceil(vis.length / 2), arriba = vis.slice(0, nTop), abajo = vis.slice(nTop);
      const SLOTS = A ? {0: [], 1: [1], 2: [0, 2], 3: [0, 1, 2]} : {3: [0, 1, 3], 4: [0, 1, 2, 3]};
      const activos = vis.filter(a => TRABAJA.has(est.get(a.id))).length;
      lluvia(L, t, vis.length ? activos / vis.length : 0);
      vuelos = vuelos.filter(v => vis.some(a => a.id === v.id));
      const fichas = [], lado = {top: {L: 0, R: 0}, bot: {L: 0, R: 0}};
      if (vertical) vis.forEach((a, i) => { // tronco por el centro (x 24) y una rama a cada caja
        const der = i % 2, x = der ? 26 : 0, y = 11 + Math.floor(i / 2) * 10, tipo = tipoDe(a);
        fichas.push({a, tipo, c: COLOR[tipo], x, y, ruta: ruta([[24, D.y + D.h], [24, y + 4], [der ? 25 : 23, y + 4]])});
      });
      else if (grilla) vis.forEach((a, i) => { // bus bajo el director (fila 11) y una bajada por el pasillo izquierdo de cada columna
        const g = (i % 4) * 25, y = 12 + Math.floor(i / 4) * 10, tipo = tipoDe(a);
        fichas.push({a, tipo, c: COLOR[tipo], x: g + 1, y, ruta: ruta([[cx, D.y + D.h], [cx, 11], [g, 11], [g, y + 4], [g + 1, y + 4]])});
      });
      else for (const [fila, lista] of [['top', arriba], ['bot', abajo]]) lista.forEach((a, i) => {
        const x = G.xs[SLOTS[lista.length][i]], y = fila === 'top' ? G.top : G.bot, centro = x + Math.floor(G.w / 2);
        let pts;
        if (centro >= D.x - 2 && centro <= D.x + D.w + 1) { // encima o debajo del director: baja recto
          const vx = Math.min(D.x + D.w - 3, Math.max(D.x + 2, centro));
          pts = fila === 'top' ? [[vx, D.y - 1], [vx, y + G.h]] : [[vx, D.y + D.h], [vx, y - 1]];
        } else {
          const s = centro < cx ? 'L' : 'R', n = lado[fila][s]++, sx = s === 'L' ? D.x - 1 : D.x + D.w;
          const r = fila === 'top' ? D.y + 2 + n : D.y + D.h - 3 - n;
          pts = [[sx, r], [centro, r], [centro, fila === 'top' ? y + G.h : y - 1]];
        }
        const tipo = tipoDe(a);
        fichas.push({a, tipo, c: COLOR[tipo], x, y, ruta: ruta(pts)});
      });
      m.zonas = [...fichas.map(f => ({id: f.a.id, x: f.x, y: f.y, w: G.w, h: G.h})), {id: director.id, x: D.x, y: D.y, w: D.w, h: D.h}]; // para el clic
      // pistas y paquetes en vuelo; al llegar, destella quien recibe
      for (const fi of fichas) traza(L, fi.ruta, vuelos.some(v => v.id === fi.a.id) || TRABAJA.has(est.get(fi.a.id)) ? fi.c : '#262C2E');
      vuelos = vuelos.filter(v => {
        const fi = fichas.find(f => f.a.id === v.id), pos = (t - v.t0) * 0.7;
        if (pos >= fi.ruta.length) { destellos.set(v.sale ? v.id : director.id, t); return false; }
        paquete(L, fi.ruta, pos, fi.c, !v.sale); return true;
      });
      const brilla = id => t - (destellos.get(id) ?? -99) < 4;
      for (const fi of fichas) {
        const e = est.get(fi.a.id) ?? 'inactivo', activo = TRABAJA.has(e), acc = accionDe(fi.tipo, e);
        const tx = textos.get(fi.a.id);
        let s = tx?.s ?? (activo ? 'trabajando' : 'en espera');
        if (activo && tx) { const n = Math.max(0, Math.floor((t - tx.t) * 0.9)); s = s.slice(0, n) + (n < s.length || (t % 8) < 4 ? '▌' : ' '); }
        panel(L, fi.x, fi.y, G.w, G.h, fi.a.nombre.toUpperCase(), brilla(fi.a.id) ? '#EAFFEA' : activo ? fi.c : OSCURO, activo || brilla(fi.a.id));
        sprite(L, fi.x + 2, fi.y + 1, figura(fi.tipo, acc, k, t), fi.tipo === 'generico' ? GRIS_ROBOT : PAL);
        const ancho = A ? G.w - 21 : G.w - 4, color = e === 'fallo' ? '#E26D5A' : activo ? CLARO : APAGADO;
        const [mx, my, sy] = A ? [fi.x + 19, fi.y + 2, fi.y + 4] : [fi.x + 2, fi.y + 7, fi.y + 8];
        L.put(mx, my, corto(fi.a.modelo, ancho), APAGADO);
        L.put(mx, sy, ((activo ? giro + ' ' : '  ') + s).slice(0, ancho), color);
        if (A && activo) { const n = (k % 6) + 1; L.put(fi.x + 19, fi.y + 6, '▰'.repeat(n) + '▱'.repeat(6 - n), fi.c); }
      }
      // director
      const de = est.get(director.id) ?? 'inactivo', subTrabajan = activos > 0;
      const dAcc = de === 'pensando' ? 'piensa' : t - reparte < 30 ? 'reparte' : t - celebra < 40 ? 'celebra' : subTrabajan || TRABAJA.has(de) ? 'vigila' : 'espera';
      const dTipo = ['haiku', 'sonnet'].includes(tipoDe(director)) ? 'opus' : tipoDe(director);
      panel(L, D.x, D.y, D.w, D.h, 'DIRECTOR · ' + (director.modelo || director.nombre), brilla(director.id) ? '#EAFFEA' : dAcc === 'celebra' ? '#E8C547' : (t % 14) < 7 ? '#D97757' : '#8A4A33', true);
      sprite(L, D.x + 4, D.y + 1, figura(dTipo, dAcc, k, t), dTipo === 'generico' ? GRIS_ROBOT : PAL);
      if (dAcc === 'piensa') L.put(D.x + 19, D.y + 1, (t % 12) < 6 ? '?' : '¿', '#E8C547');
      if (dAcc === 'celebra') [[D.x + 2, D.y + 1], [D.x + 21, D.y + 1], [D.x + 20, D.y + 5], [D.x + 2, D.y + 6]].forEach(([x, y], i) => L.put(x, y, ((t + i * 3) % 8) < 4 ? '✦' : '·', '#E8C547'));
      const dEst = (dAcc === 'espera' ? ' ' : giro) + ' ' + {piensa: 'planifica', reparte: 'reparte', vigila: 'vigila', celebra: 'listo', espera: 'en espera'}[dAcc];
      L.put(cx - Math.floor(dEst.length / 2), D.y + 7 + (A ? 1 : 0), dEst, CLARO);
      if (!vis.length) L.put(cx - 15, D.y + D.h + 1, 'sin subagentes activos en el equipo', APAGADO);
      // aviso cuando un agente espera tu respuesta
      if (ayuda) {
        const [x, y, w] = vertical ? [2, 3, 45] : grilla ? [64, 2, 34] : [65, 12, 34], c = (t % 8) < 4 ? '#E8C547' : '#8A6F1E';
        L.put(x, y, '┌' + '─'.repeat(w - 2) + '┐', c);
        for (let r = 1; r <= 3; r++) L.put(x, y + r, '│' + ' '.repeat(w - 2) + '│', c);
        L.put(x, y + 4, '└' + '─'.repeat(w - 2) + '┘', c);
        L.put(x + 2, y, ' ESPERA TU RESPUESTA ', FONDO, '#E8C547');
        L.put(x + 2, y + 1, corto(nombre(ayuda.id) + ' necesita ayuda', w - 4), CLARO);
        L.put(x + 2, y + 2, 'contesta en el chat', VERDE);
      }
      // cabecera y pie
      L.put(0, 0, 'LINCE · hub del equipo', '#8E999C');
      const hora = new Date().toTimeString().slice(0, 5);
      L.put(ww - 6, 0, hora, APAGADO);
      const n = Math.floor((t - log.t) * 1.3);
      L.put(0, hh - 3, log.s.slice(0, n) + ((t % 8) < 4 ? '▌' : ''), VERDE);
      L.put(0, hh - 2, linea, CLARO);
      L.put(0, hh - 1, corto(' [lince] ' + (sesion || 'sesión'), vertical ? 30 : 60).padEnd(ww, ' '), FONDO, VERDE);
      const der = `activos ${activos}/${vis.length} `;
      L.put(ww - der.length, hh - 1, der, FONDO, VERDE);
      if (t - glitch < 4) L.glitch(t * 7 + 3);
      return L.g;
    },
  };
  return m;
}

/* ---------- dibujo en canvas: cada carácter en su celda exacta (las cajas no se corren) ---------- */
// Trazos de caja como segmentos: izquierda, derecha, arriba, abajo.
const CAJA = {'─': 'lr', '│': 'ud', '┌': 'rd', '┐': 'ld', '└': 'ru', '┘': 'lu', '┴': 'lru', '┬': 'lrd', '├': 'udr', '┤': 'udl', '┼': 'lrud'};
export function pintarCanvas(ctx, g, cw, ch) {
  const gh = g.length, gw = g[0].length;
  ctx.fillStyle = FONDO; ctx.fillRect(0, 0, gw * cw, gh * ch);
  ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
  ctx.font = `${Math.round(ch * 0.62)}px "Cascadia Mono", Consolas, "JetBrains Mono", monospace`;
  const gr = Math.max(1, Math.round(cw / 6)), mx = Math.floor((cw - gr) / 2), my = Math.floor((ch - gr) / 2);
  for (let y = 0; y < gh; y++) for (let x = 0; x < gw; x++) {
    const [c, col, bg] = g[y][x], px = x * cw, py = y * ch;
    if (bg) { ctx.fillStyle = bg; ctx.fillRect(px, py, cw, ch); }
    if (c === ' ') continue;
    ctx.fillStyle = col;
    if (c === '█') ctx.fillRect(px, py, cw, ch);
    else if (c === '▀') ctx.fillRect(px, py, cw, ch / 2);
    else if (c === '▄') ctx.fillRect(px, py + ch / 2, cw, ch / 2);
    else if (c === '▌') ctx.fillRect(px, py + 1, Math.ceil(cw / 2), ch - 2);
    else if (CAJA[c]) {
      const s = CAJA[c];
      if (s.includes('l')) ctx.fillRect(px, py + my, mx + gr, gr);
      if (s.includes('r')) ctx.fillRect(px + mx, py + my, cw - mx, gr);
      if (s.includes('u')) ctx.fillRect(px + mx, py, gr, my + gr);
      if (s.includes('d')) ctx.fillRect(px + mx, py + my, gr, ch - my);
    } else ctx.fillText(c, px + cw / 2, py + ch / 2 + 1, cw);
  }
}

/** Monta el hub en `caja`. Anima solo mientras se ve; un toque lo pausa. */
/** `vertical(caja)`: si da verdadero, cuadro de pie que llena el ancho (se baja con el dedo, nunca de lado). */
export function montarHub(caja, {celdaMin = 6, alElegir = null, vertical = () => false} = {}) {
  const cv = document.createElement('canvas');
  cv.className = 'hub-cv'; cv.setAttribute('role', 'img'); cv.setAttribute('aria-label', 'Hub del equipo: el director y sus subagentes en vivo');
  cv.title = 'Toca para pausar o seguir';
  caja.append(cv);
  const ctx = cv.getContext('2d'), motor = crearMotor();
  let pausa = false, tam = '', dims = [W, H];
  const pintar = () => {
    const dePie = vertical(caja), g = motor.cuadro(dePie), gw = g[0].length, gh = g.length;
    const alto = !dePie && caja.clientHeight ? Math.floor(caja.clientHeight / (gh * 2)) : Infinity; // de lado cabe entero; de pie llena el ancho
    const cw = Math.max(celdaMin, Math.min(Math.floor(caja.clientWidth / gw), alto)), ch = cw * 2, dpr = window.devicePixelRatio || 1;
    if (tam !== `${cw}:${dpr}:${gw}:${gh}`) {
      tam = `${cw}:${dpr}:${gw}:${gh}`;
      cv.width = gw * cw * dpr; cv.height = gh * ch * dpr;
      cv.style.width = gw * cw + 'px'; cv.style.height = gh * ch + 'px';
      dims = [gw, gh];
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    pintarCanvas(ctx, g, cw, ch);
  };
  const iv = setInterval(() => { if (!pausa && caja.offsetParent !== null && !document.hidden) { motor.tick(); pintar(); } }, 90);
  // Clic en una caja: alElegir(id) si se pidió; en el fondo, pausa o sigue.
  cv.addEventListener('click', e => {
    const r = cv.getBoundingClientRect(), x = (e.clientX - r.left) / r.width * dims[0], y = (e.clientY - r.top) / r.height * dims[1];
    const z = alElegir && motor.zonas?.find(z => x >= z.x && x < z.x + z.w && y >= z.y && y < z.y + z.h);
    if (z) alElegir(z.id); else pausa = !pausa;
  });
  return {motor, pintar, parar: () => clearInterval(iv), pausar: v => { pausa = v ?? !pausa; return pausa; }};
}
