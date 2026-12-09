// PRUEBA DE HUMO MANUAL de los sistemas con CLIs REALES (gasta un poco de cuota: Claude, Gemini, NVIDIA y opencode/DeepSeek).
// Un Lince aislado (orquestador y proyecto temporales, copia de tu lince.toml) con tareas mínimas. Las llaves se usan solo a
// través del propio Lince; no se tocan ni se imprimen.
//
//   node tests/e2e/humo-real.mjs [sistema…]     (claude | gemini | equipo | copia | beta; por defecto los tres primeros).
// `beta` importa tu agente-beta (en solo lectura) y le hace UNA pregunta corta: no genera nada.
// Necesita `cargo build`. `copia` es el mínimo para probar la escritura en copia aparte y su integración.
import {spawn, execFileSync} from 'node:child_process';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'debug', 'lince.exe');
const PUERTO = 7990, URL_ = `http://127.0.0.1:${PUERTO}`;
const dormir = ms => new Promise(r => setTimeout(r, ms));
const tmp = mkdtempSync(join(tmpdir(), 'lince-humo-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto');
mkdirSync(orq, {recursive: true}); mkdirSync(proyecto, {recursive: true});
for (const x of ['assets', 'agentes', 'mcp', 'claude-aislado.json']) if (existsSync(join(raiz, x))) cpSync(join(raiz, x), join(orq, x), {recursive: true});
writeFileSync(join(orq, 'lince.toml'), readFileSync(join(raiz, 'lince.toml'), 'utf8')
  .replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(proyecto)}`));
writeFileSync(join(proyecto, 'README.md'), 'LINEA-DE-HUMO\n');
const git = (...a) => execFileSync('git', ['-C', proyecto, '-c', 'user.name=t', '-c', 'user.email=t@local', ...a], {stdio: 'pipe'});
git('init', '-q'); git('add', '-A'); git('commit', '-qm', 'base');

const leer = 'Responde SOLO con la primera línea de `README.md`.';
const SISTEMAS = {
  // Director hijo Claude: arma él su equipo (un Claude barato).
  claude: {nombre: 'Humo Claude', modelo: 'sonnet-5-5', objetivo: `Crea UN subagente llamado lector con el modelo haiku-5-5 y pídele: «${leer}». Después responde con esa línea.`},
  // Director hijo Gemini: arma él su equipo (prueba el formato <equipo> de un modelo no Claude).
  gemini: {nombre: 'Humo Gemini', modelo: 'neon-low', objetivo: `Crea UN subagente llamado lector con el modelo neon-low y pídele: «${leer}». Después responde con esa línea.`},
  // Equipo elegido: una CLI de cada clase leyendo, y un Claude barato escribiendo.
  equipo: {nombre: 'Humo equipo', modelo: 'neon-low', escribe: true,
    objetivo: `En tu primera respuesta da una orden a CADA subagente. A claude, gemini, nvidia y opencode: «${leer}». Al subagente escritor: «Crea el archivo humo.txt con el texto humo». Luego resume qué respondió cada uno.`,
    equipo: [{nombre: 'claude', modelo: 'haiku-5-5'}, {nombre: 'gemini', modelo: 'neon-low'}, {nombre: 'nvidia', modelo: 'minimax-m3-1-flash'},
      {nombre: 'opencode', modelo: 'deepseek-v4-flash'}, {nombre: 'escritor', modelo: 'haiku-5-5', escribe: true}]},
  copia: {nombre: 'Humo copia', modelo: 'neon-low', escribe: true, objetivo: 'Pide al subagente escritor: «Crea el archivo humo.txt con el texto humo». Luego responde que está hecho.',
    equipo: [{nombre: 'escritor', modelo: 'haiku-5-5', escribe: true}]},
};
const pedidos = process.argv.slice(2).length ? process.argv.slice(2) : ['claude', 'gemini', 'equipo'];

const srv = spawn(exe, ['--sin-ventana'], {cwd: orq, stdio: 'ignore'});
const salir = () => { try { srv.kill(); } catch { /* ya salió */ } };
process.on('exit', salir);
const api = async (m, ruta, cuerpo) => {
  const r = await fetch(URL_ + ruta, {method: m, headers: {'content-type': 'application/json'}, body: cuerpo ? JSON.stringify(cuerpo) : undefined});
  const texto = await r.text();
  return {estado: r.status, texto, json: () => JSON.parse(texto)};
};

async function beta(sesion) {
  const t0 = Date.now();
  const carpeta = process.env.CARPETA_AGENTE ?? '';
  const c = await api('POST', '/api/sistemas/importar', {sesion, nombre: 'agente-beta', modelo: 'sonnet-5-5', carpeta, escribe: false});
  if (c.estado !== 200) { console.log('== beta: no se importó:', c.texto); return; }
  const id = c.json().id;
  await api('POST', `/api/sistemas/${id}/lanzar`);
  const l = await api('POST', `/api/sistemas/${id}/tarea`, {tarea: '¿Cuál es tu objetivo principal? Responde en UNA frase, de memoria, sin delegar ni generar nada.'});
  if (l.estado !== 200) { console.log('== beta: no aceptó la tarea:', l.texto); return; }
  let s;
  while (Date.now() - t0 < 6 * 60000) {
    await dormir(3000);
    s = (await api('GET', '/api/sistemas')).json().sistemas.find(x => x.id === id);
    if (s.fase !== 'corriendo') break;
  }
  console.log(`\n== beta: ${s.fase} (${((Date.now() - t0) / 1000).toFixed(0)} s) · ${s.turnos} rondas · ${s.tokens} tokens · ${s.motivo}`);
  console.log('   equipo:', s.equipo.map(e => e.id).join(', '), '· MCP:', s.importado.mcp.join(', '));
  console.log('   respuesta:', (s.entrega?.resumen ?? '(sin respuesta)').slice(0, 400));
}

try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(URL_ + '/api/agentes')).ok) break; } catch { /* aún no */ } await dormir(200); }
  const sesion = (await api('GET', '/api/sesiones')).json()[0].id;
  for (const clave of pedidos) {
    if (clave === 'beta') { await beta(sesion); continue; }
    const t0 = Date.now(), p = SISTEMAS[clave];
    const c = await api('POST', '/api/sistemas', {sesion, propuesta: {carpeta: '', permanente: true, presupuesto: {turnos: 3, tokens: 400000, minutos: 12}, ...p}});
    if (c.estado !== 200) { console.log(`== ${clave}: no se creó: ${c.texto}`); continue; }
    const id = c.json().id, l = await api('POST', `/api/sistemas/${id}/lanzar`);
    if (l.estado !== 200) { console.log(`== ${clave}: no se lanzó: ${l.texto}`); continue; }
    let s;
    while (Date.now() - t0 < 13 * 60000) {
      await dormir(3000);
      s = (await api('GET', '/api/sistemas')).json().sistemas.find(x => x.id === id);
      if (s.fase !== 'corriendo') break;
    }
    console.log(`\n== ${clave}: ${s.fase} (${((Date.now() - t0) / 1000).toFixed(0)} s) · ${s.turnos} rondas · ${s.tokens} tokens · ${s.motivo}`);
    console.log('   equipo:', s.equipo.map(e => `${e.id}=${e.modelo}`).join(', ') || '(ninguno)');
    for (const linea of s.bitacora) console.log('  ', linea.slice(0, 150));
    if (s.entrega) console.log('   archivos:', s.entrega.archivos.join(', ') || '(ninguno)');
    if (p.escribe) {
      const humo = join(proyecto, 'humo.txt'), ver = () => existsSync(humo) ? JSON.stringify(readFileSync(humo, 'utf8').trim()) : 'no está';
      console.log('   copia aparte:', s.worktree || '(no: sobre la carpeta)');
      console.log('   diff neto:', (await api('GET', `/api/sistemas/${id}/diff`)).json().archivos.map(a => `${a.estado} ${a.ruta}`).join(', ') || '(vacío)');
      console.log('   en tu carpeta antes de aprobar:', ver());
      console.log('   aprobar:', (await api('POST', `/api/sistemas/${id}/aprobar`)).texto.slice(0, 200), '· después:', ver());
      if (existsSync(humo)) rmSync(humo);
    }
    if (s.fase === 'corriendo') await api('POST', `/api/sistemas/${id}/apagar`);
  }
  console.log('\nGasto de la pestaña:', (await api('GET', `/api/sesiones/${sesion}/gasto`)).texto.slice(0, 900));
} catch (e) {
  console.error('FALLÓ:', e.message);
  process.exitCode = 1;
} finally {
  salir();
  await dormir(800);
  try { rmSync(tmp, {recursive: true, force: true}); } catch { /* aún abierto */ }
}
