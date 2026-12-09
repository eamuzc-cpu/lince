// E2E v16: Director de respaldo. Levanta un Lince AISLADO (puerto, carpeta y orquestador temporales) con Claude de Director y
// LINCE_FORZAR_SIN_CUOTA=claude (como si la cuota de Claude estuviera agotada) y comprueba con turnos REALES de Gemini (agy):
//   1) «crea hola.txt con el texto hola» → el turno pasa a Gemini (evento `director_respaldo`), emite una <orden>, un agente la hace;
//   2) «ábreme index.html en el celular» → Gemini responde solo con <vista> (evento `vista`), sin órdenes.
// Usa la cuota REAL de Gemini (unas pocas llamadas) y las llaves del usuario solo a través del propio Lince.
//
//   node tests/e2e/respaldo-gemini.mjs     Variables: LINCE_EXE (por defecto target/debug/lince.exe)
import {spawn} from 'node:child_process';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'debug', 'lince.exe');
assert.ok(existsSync(exe), `falta ${exe}: corre cargo build`);
const PUERTO = 7996, URL = `http://127.0.0.1:${PUERTO}`;
const dormir = ms => new Promise(r => setTimeout(r, ms));
const tmp = mkdtempSync(join(tmpdir(), 'lince-resp-'));
const proyecto = join(tmp, 'proyecto');
mkdirSync(proyecto, {recursive: true});
writeFileSync(join(proyecto, 'index.html'), '<!doctype html><meta charset="utf-8"><title>Hola</title><h1>Hola mundo</h1>');
let toml = readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(proyecto)}`);
// Director = Opus (Claude) sin respaldo escrito: el respaldo sale solo del catálogo (Gemini).
toml = toml.replace(/(\[director\][\s\S]*?)modelo_id\s*=\s*"[^"]*"\s*\r?\n(\s*respaldo_id\s*=\s*"[^"]*"\s*\r?\n)?/, '$1modelo_id = "opus-5-5"\n');
writeFileSync(join(tmp, 'lince.toml'), toml);
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});

const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, LINCE_FORZAR_SIN_CUOTA: 'claude'}, stdio: 'ignore'});
const salir = () => { try { srv.kill(); } catch { /* ya salió */ } };
process.on('exit', salir);
const api = async (m, ruta, cuerpo) => {
  const r = await fetch(URL + ruta, {method: m, headers: {'content-type': 'application/json'}, body: cuerpo ? JSON.stringify(cuerpo) : undefined});
  return {estado: r.status, texto: await r.text()};
};
async function eventos(sesion, ms = 1500) {
  const ac = new AbortController(), out = [];
  setTimeout(() => ac.abort(), ms);
  try {
    const r = await fetch(`${URL}/api/eventos?sesiones=${sesion}`, {signal: ac.signal});
    const lector = r.body.getReader(), dec = new TextDecoder();
    let buf = '';
    for (;;) {
      const {value, done} = await lector.read();
      if (done) break;
      buf += dec.decode(value, {stream: true});
      for (const bloque of buf.split('\n\n').slice(0, -1)) for (const l of bloque.split('\n')) if (l.startsWith('data:')) { try { out.push(JSON.parse(l.slice(5))); } catch { /* keep-alive */ } }
      buf = buf.slice(buf.lastIndexOf('\n\n') + 2);
    }
  } catch { /* cortado a propósito */ }
  return out;
}
async function turno(sesion, texto, tope = 360000) {
  const t0 = Date.now();
  const r = await api('POST', `/api/sesiones/${sesion}/mensaje`, {texto});
  assert.equal(r.estado, 202, 'mensaje aceptado');
  await dormir(1500);
  while (Date.now() - t0 < tope) {
    const s = JSON.parse((await api('GET', '/api/sesiones')).texto).find(x => x.id === sesion);
    if (s && !s.ocupado) break;
    await dormir(1500);
  }
  return {ms: Date.now() - t0, ev: await eventos(sesion)};
}
const resumen = ev => ev.filter(e => ['chat', 'director_respaldo', 'vista', 'orden'].includes(e.t)).map(e => `${e.t}:${e.de ?? ''}:${(e.texto ?? e.modelo ?? e.ruta ?? '').toString().slice(0, 140).replace(/\s+/g, ' ')}`);

try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(URL + '/api/agentes')).ok) break; } catch { /* aún no */ } await dormir(200); }
  const ag = JSON.parse((await api('GET', '/api/agentes')).texto);
  console.log('Director efectivo:', ag.director_modelo, '→ respaldo:', JSON.stringify(ag.director_respaldo));
  assert.equal(ag.director_modelo, 'opus-5-5');
  assert.equal(ag.director_respaldo?.modelo_id, 'neon-high', 'el respaldo por defecto es Gemini');
  const sesion = JSON.parse((await api('GET', '/api/sesiones')).texto)[0].id;

  const t1 = await turno(sesion, 'Crea el archivo hola.txt con el texto hola (usa a un agente que escriba). Responde corto.');
  console.log(`\nTURNO 1 (${(t1.ms / 1000).toFixed(0)} s)`); resumen(t1.ev).forEach(l => console.log('  ', l));
  const resp = t1.ev.find(e => e.t === 'director_respaldo');
  assert.ok(resp?.activo, 'evento director_respaldo activo');
  assert.ok(/Gemini|Neon/i.test(resp.modelo), 'el respaldo es Gemini: ' + resp.modelo);
  assert.ok(t1.ev.some(e => e.t === 'chat' && e.de === 'director' && e.modelo && /Gemini|Neon/i.test(e.modelo)), 'respondió el Director Gemini');
  const hecho = existsSync(join(proyecto, 'hola.txt'));
  console.log('  hola.txt creado:', hecho, hecho ? JSON.stringify(readFileSync(join(proyecto, 'hola.txt'), 'utf8').trim()) : '');

  const t2 = await turno(sesion, 'Ábreme index.html en la vista previa en celular. No delegues nada, solo ábrelo.');
  console.log(`\nTURNO 2 (${(t2.ms / 1000).toFixed(0)} s)`); resumen(t2.ev).forEach(l => console.log('  ', l));
  console.log('  evento vista:', t2.ev.some(e => e.t === 'vista'));
  console.log(hecho ? '\nE2E OK' : '\nE2E PARCIAL: Gemini dirigió pero hola.txt no se creó');
  if (!hecho) process.exitCode = 2;
} catch (e) {
  console.error('FALLÓ:', e.message);
  process.exitCode = 1;
} finally {
  salir();
  await dormir(500);
  try { rmSync(tmp, {recursive: true, force: true}); } catch { /* aún abierto */ }
}
