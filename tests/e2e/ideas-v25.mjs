// E2E v25 (ideas) con CLIs FALSAS en un Lince aislado (no gasta cuota): tope por tarea, borrador gratis, avisos al celular,
// @nota, duelo de modelos, anillo de cuota y eclipse.
//
//   node tests/e2e/ideas-v25.mjs     Variables: LINCE_EXE, CAPTURA (carpeta para las capturas)
import {spawn, execFileSync} from 'node:child_process';
import {existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'debug', 'lince.exe');
assert.ok(existsSync(exe), `falta ${exe}: corre cargo build`);
const core = process.env.PLAYWRIGHT_CORE ?? [
  join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'),
  join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core'),
].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
assert.ok(core && navegador, 'faltan playwright-core o el navegador');
const {chromium} = createRequire(import.meta.url)(core);

const PUERTO = 7994, URL_ = `http://127.0.0.1:${PUERTO}`;
const dormir = ms => new Promise(r => setTimeout(r, ms));
const tmp = mkdtempSync(join(tmpdir(), 'lince-v25-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto'), temporales = join(tmp, 'temp'), recibido = join(tmp, 'recibido.log');
for (const d of [orq, proyecto, join(tmp, 'local'), temporales]) mkdirSync(d, {recursive: true});
const llave = 'nvapi-' + 'Zz9'.repeat(20);
writeFileSync(join(proyecto, 'hola.txt'), 'hola\n');
writeFileSync(join(proyecto, 'Receta secreta.md'), `# Receta secreta\n\nEl ingrediente de la receta es cardamomo.\n\nLlave: ${llave}\n`);
const git = (...a) => execFileSync('git', ['-C', proyecto, '-c', 'user.name=t', '-c', 'user.email=t@local', ...a]);
git('init', '-q'); git('add', '-A'); git('commit', '-qm', 'base');

const falso = join(tmp, 'falso.mjs');
writeFileSync(falso, `
import {readFileSync, writeFileSync, appendFileSync} from 'node:fs';
const [rol] = process.argv.slice(2);
const todo = readFileSync(0, 'utf8');
appendFileSync(${JSON.stringify(recibido)}, '\\n=== ' + rol + ' ===\\n' + todo);
if (rol === 'a') { writeFileSync('hola.txt', 'hola\\nde A\\n'); console.log('cambié hola.txt'); }
else if (rol === 'b') { writeFileSync('b.txt', 'de B\\n'); console.log('creé b.txt'); }
else if (rol === 'pro') { appendFileSync('hola.txt', 'revisado\\n'); console.log('revisado'); }
else {
  const msg = todo.split('MENSAJE PARA EL DIRECTOR:').pop();
  console.log(msg.includes('PIDE-CAMBIO') ? '<orden para="implementador">agrega una línea a hola.txt</orden>' : 'listo');
}
`);
const modelo = (id, costo, dirige) => `[[modelos]]
id = "falso-${id}"
nombre = "Falso ${id}"
comando = [${JSON.stringify(process.execPath)}, ${JSON.stringify(falso)}, "${id}"]
formato = "texto"
entrada = "stdin"
costo = "${costo}"
puede_editar = true
puede_dirigir = ${dirige}
timeout_s = 120
`;
writeFileSync(join(orq, 'lince.toml'), `[servidor]
puerto = ${PUERTO}
[proyecto]
carpeta = ${JSON.stringify(proyecto)}
${modelo('dir', 'pago', true)}
${modelo('pro', 'pago', false)}
${modelo('a', 'gratis', false)}
${modelo('b', 'gratis', false)}
[director]
id = "director"
nombre = "Director"
modelo_id = "falso-dir"
[[agentes]]
id = "implementador"
nombre = "Implementador"
modelo_id = "falso-pro"
rol = "escribe"
solo_lectura = false
`);

// HOME falso: el Lince aislado no debe levantar tus servidores MCP reales (llenan el disco con sus cachés).
mkdirSync(join(tmp, 'casa'), {recursive: true});
const srv = spawn(exe, ['--sin-ventana'], {cwd: orq, env: {...process.env, USERPROFILE: join(tmp, 'casa'), LOCALAPPDATA: join(tmp, 'local'), TEMP: temporales, TMP: temporales}, stdio: 'ignore'});
let nav;
const corte = new AbortController();
process.on('exit', () => { try { srv.kill(); } catch { /* ya salió */ } });
const api = async (m, ruta, cuerpo) => {
  const r = await fetch(URL_ + ruta, {method: m, headers: {'content-type': 'application/json'}, body: cuerpo ? JSON.stringify(cuerpo) : undefined});
  const texto = await r.text();
  return {estado: r.status, texto, json: () => JSON.parse(texto)};
};
async function hasta(que, cond, ms = 150000) {
  for (const t0 = Date.now(); Date.now() - t0 < ms; await dormir(250)) { const v = await cond(); if (v) return v; }
  throw new Error('no llegó: ' + que);
}
const eventos = [];
async function escuchar(sesion) {
  const r = await fetch(`${URL_}/api/eventos?sesiones=${sesion}`, {signal: corte.signal});
  let resto = '';
  const d = new TextDecoder();
  for await (const trozo of r.body) {
    const lineas = (resto + d.decode(trozo, {stream: true})).split('\n');
    resto = lineas.pop();
    for (const l of lineas) if (l.startsWith('data:')) try { eventos.push(JSON.parse(l.slice(5))); } catch { /* otro formato */ }
  }
}
const evento = (que, cond) => hasta(que, () => eventos.find(cond), 90000);
const libre = sesion => hasta('turno libre', async () => (await api('GET', '/api/sesiones')).json().find(s => s.id === sesion && !s.ocupado));
const captura = async (pag, nombre) => { if (process.env.CAPTURA) await pag.screenshot({path: join(process.env.CAPTURA, `captura-v25-${nombre}.png`)}); };

try {
  await hasta('servidor', () => fetch(URL_).then(r => r.ok, () => false), 30000);
  const sesion = (await api('GET', '/api/sesiones')).json()[0].id;
  escuchar(sesion).catch(() => {});
  const s = `/api/sesiones/${sesion}`;

  // 5, 1 y 4: tope de 1 turno por tarea → pausa y pregunta; sigue; borrador gratis + revisión; avisos al celular.
  assert.equal((await api('PUT', `${s}/gasto`, {propio: null, tarea: {turnos: 1}})).estado, 200);
  assert.equal((await api('PUT', `${s}/borrador`, {activo: true})).estado, 204);
  assert.equal((await api('POST', `${s}/mensaje`, {texto: 'PIDE-CAMBIO'})).estado, 202);
  await evento('pausa por tope de tarea', e => e.t === 'presupuesto_pausa' && e.tarea === true);
  await evento('aviso de aprobación', e => e.t === 'aviso_movil' && e.tipo === 'aprobacion');
  assert.equal(readFileSync(join(proyecto, 'hola.txt'), 'utf8').trim(), 'hola', 'en pausa no se ejecuta nada');
  assert.equal((await api('POST', `${s}/presupuesto/decidir`, {seguir: true})).estado, 200);
  await evento('borrador revisado', e => e.t === 'borrador');
  await evento('aviso de término', e => e.t === 'aviso_movil' && e.tipo === 'termino');
  await libre(sesion);
  assert.equal(readFileSync(join(proyecto, 'hola.txt'), 'utf8').replaceAll('\r', ''), 'hola\nde A\nrevisado\n');
  console.log('ok tope por tarea, borrador gratis y avisos');
  await api('PUT', `${s}/gasto`, {propio: null, tarea: {}});
  await api('PUT', `${s}/borrador`, {activo: false});
  git('add', '-A'); git('commit', '-qm', 'tras el borrador');

  // 3: @nota
  await hasta('índice de notas', async () => (await api('GET', '/api/constelacion/notas?q=rece')).json().notas.length, 60000);
  assert.equal((await api('POST', `${s}/mensaje`, {texto: '@[[Receta secreta]] ¿qué ingrediente lleva la receta?'})).estado, 202);
  await libre(sesion);
  const dir = await hasta('el director recibe el extracto', () => { const t = readFileSync(recibido, 'utf8'); return t.includes('<nota titulo="Receta secreta">') && t; });
  assert.ok(dir.includes('cardamomo'));
  assert.ok(!dir.includes(llave), 'la llave de la nota no sale');
  console.log('ok @nota');

  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const pag = await (await nav.newContext({viewport: {width: 1400, height: 900}})).newPage();
  const errores = [];
  pag.on('pageerror', e => errores.push(e.message));
  await pag.goto(URL_);
  await pag.waitForFunction(() => window.__lince?.M.ok && window.__lince.activa, null, {timeout: 60000});
  await pag.keyboard.press('Escape'); // asistente de primer uso, si aparece
  await pag.locator('#txt').click();
  await pag.locator('#txt').pressSequentially('@Rece');
  await pag.locator('.notas-lista [role=option]').first().waitFor();
  assert.ok(await pag.evaluate(() => { const l = document.querySelector('.notas-lista'), r = l.getBoundingClientRect(); return l.contains(document.elementFromPoint(r.x + 8, r.y + 8)); }), 'la lista queda por encima del chat');
  await captura(pag, 'nota');
  await pag.keyboard.press('Enter');
  assert.equal(await pag.locator('#txt').inputValue(), '@[[Receta secreta]]', 'Enter elige la nota y no envía');
  await pag.locator('#txt').fill('');
  console.log('ok autocompletado de notas');

  // 5: los topes se editan desde el chip de gasto
  await pag.locator('#chip-gasto').click();
  await pag.getByLabel('Turnos por tarea').waitFor();
  await captura(pag, 'tope');
  await pag.keyboard.press('Escape');

  // 7: duelo
  await pag.locator('#btn-duelo').click();
  await pag.locator('.duelo-pedido').fill('mejora el proyecto');
  await pag.waitForFunction(() => document.querySelectorAll('.duelo-sel option').length === 4);
  await pag.getByRole('button', {name: 'Competir'}).click();
  await pag.locator('.duelo-col').nth(1).waitFor({timeout: 90000});
  assert.ok(!existsSync(join(proyecto, 'b.txt')), 'competir no toca tu carpeta');
  await captura(pag, 'duelo');
  await pag.getByRole('button', {name: 'Aplicar este'}).nth(1).click();
  await hasta('resultado aplicado', () => existsSync(join(proyecto, 'b.txt')), 30000);
  assert.ok(!readFileSync(join(proyecto, 'hola.txt'), 'utf8').includes('de A\nrevisado\nde A'), 'solo el elegido');
  assert.equal(execFileSync('git', ['-C', proyecto, 'worktree', 'list']).toString().trim().split('\n').length, 1, 'sin copias sobrantes');
  await pag.locator('.duelo').waitFor({state: 'detached', timeout: 90000});
  console.log('ok duelo');

  // 2 y 6: anillo de cuota y eclipse, por el mismo camino que usan los saldos reales
  await pag.evaluate(() => {
    const L = window.__lince, ahora = Math.floor(Date.now() / 1000);
    for (const a of L.cfg.agentes) a.proveedor = 'claude';
    L.recibirSaldos({sin_cuota: {implementador: 'sin cuota'}, lista: [{proveedor: 'claude', cuenta: 'principal', nombre: 'principal', estado: 'ok', actualizado: ahora,
      ventanas: [{id: '5h', usado: .68, reinicia: ahora + 3600, etiqueta: 'Sesión', nivel: 'aviso'}]}]});
  });
  await dormir(2500);
  const escena = await pag.evaluate(() => ({restante: window.__lince.M.restante, eclipses: [...window.__lince.M.eclipses.keys()]}));
  assert.ok(Math.abs(escena.restante - .32) < .001, JSON.stringify(escena));
  assert.deepEqual(escena.eclipses, ['implementador']);
  await captura(pag, 'anillo-eclipse');
  assert.deepEqual(errores, []);
  console.log('ok anillo y eclipse\nTODO OK');
} finally {
  corte.abort();
  await nav?.close();
  srv.kill();
  if (!process.env.CONSERVAR) { await dormir(1500); try { rmSync(tmp, {recursive: true, force: true, maxRetries: 8, retryDelay: 500}); } catch { /* algo sigue abierto: queda para la próxima limpieza */ } }
}
