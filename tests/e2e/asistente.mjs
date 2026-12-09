// E2E v22 (primer uso): el exe copiado fuera del repo, sin lince.toml, con LOCALAPPDATA y USERPROFILE temporales, como
// recién instalado. Siembra los datos, abre el asistente, guarda un cambio por paso y no vuelve a abrirse solo. El
// lince.toml del repo no se toca. Capturas para el README si CAPTURA_PUBLICA apunta a una carpeta.
//
//   node tests/e2e/asistente.mjs      (necesita cargo build y Playwright)      Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {createRequire} from 'node:module';
import {copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const origen = process.env.LINCE_EXE ?? join(raiz, 'target', 'debug', 'lince.exe');
const core = process.env.PLAYWRIGHT_CORE ?? [
  join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'),
  join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core'),
].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
assert.ok(existsSync(origen) && core && navegador, 'faltan el exe, playwright-core o el navegador');
const {chromium} = createRequire(import.meta.url)(core);
const dormir = ms => new Promise(r => setTimeout(r, ms));
const huella = p => existsSync(p) ? createHash('sha256').update(readFileSync(p)).digest('hex') : '';
const delRepo = huella(join(raiz, 'lince.toml'));

const PUERTO = 7987, URL = `http://127.0.0.1:${PUERTO}`;
const base = mkdtempSync(join(tmpdir(), 'lince-v22-'));
const [programa, local, home, trabajo] = ['programa', 'local', 'home', 'trabajo'].map(n => { const d = join(base, n); mkdirSync(d, {recursive: true}); return d; });
const exe = join(programa, 'lince.exe');
copyFileSync(origen, exe);
const datos = join(local, 'Lince');
// Configuración aparte solo para no chocar con el puerto de un Lince abierto: la de fábrica con otro puerto.
const propia = join(base, 'puerto.toml');
writeFileSync(propia, readFileSync(join(raiz, 'lince.ejemplo.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`));

const env = {...process.env, LOCALAPPDATA: local, USERPROFILE: home, HOME: home};
const srv = spawn(exe, ['--sin-ventana', propia], {cwd: programa, env, stdio: 'ignore'});
let nav = null;
const fin = async codigo => { try { await nav?.close(); } catch { /* ya cerrado */ } srv.kill(); await dormir(400); try { rmSync(base, {recursive: true, force: true}); } catch { /* temporal */ } process.exit(codigo); };
const paso = t => console.log('ok · ' + t);
const esperar = async (f, t = 20000) => { const t0 = Date.now(); while (Date.now() - t0 < t) { try { const v = await f(); if (v) return v; } catch { /* aún no */ } await dormir(100); } throw new Error('tiempo agotado esperando: ' + f.toString().slice(0, 140)); };
const api = async ruta => (await fetch(URL + ruta)).json();

try {
  await esperar(async () => (await fetch(URL + '/api/sesiones')).ok, 40000);
  for (const f of ['lince.toml', 'claude-aislado.json', 'agentes/agente-nvidia.ps1', 'memoria/primera-vez']) assert.ok(existsSync(join(datos, f)), `sembrado en los datos del usuario: ${f}`);
  assert.ok(!existsSync(join(programa, 'lince.toml')) && !existsSync(join(programa, 'memoria')), 'nada junto al exe');
  const estado = await api('/api/asistente');
  assert.equal(estado.pendiente, true);
  assert.equal(resolve(estado.carpeta).toLowerCase(), join(home, 'Documents', 'Lince').toLowerCase(), 'carpeta de fábrica en Documentos');
  paso('primer arranque: datos en LOCALAPPDATA, carpeta en Documentos, nada junto al exe');

  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const pag = await (await nav.newContext({viewport: {width: 1400, height: 880}})).newPage();
  const errores = []; pag.on('pageerror', e => errores.push(e.message));
  // Para las capturas públicas se cierra el panel izquierdo: enseña la ruta de la carpeta, que lleva el usuario del PC.
  if (process.env.CAPTURA_PUBLICA) await pag.addInitScript(() => localStorage.setItem('lince.docks', JSON.stringify({izq: {abierto: false, tam: 340, div: .5, slots: [{tabs: ['arch', 'mem', 'hist', 'mcp', 'camb'], activa: 'arch'}, {tabs: [], activa: null}]}, der: {abierto: true, tam: 380, div: .6, slots: [{tabs: ['chat', 'prev'], activa: 'chat'}, {tabs: ['insp'], activa: 'insp'}]}, abajo: {abierto: true, tam: 200, div: .5, slots: [{tabs: ['bit', 'sis'], activa: 'bit'}, {tabs: [], activa: null}]}})));
  await pag.goto(URL);
  const dialogo = pag.locator('.modal[aria-label="Preparar Lince"]');
  await dialogo.waitFor({timeout: 30000});
  const boton = nombre => dialogo.getByRole('button', {name: nombre, exact: true}).click();
  const titulo = n => esperar(async () => (await dialogo.locator('h4').textContent()).startsWith(`${n} de 5`));

  await titulo(1);
  await dialogo.locator('#as-mov').selectOption('reducido');
  await boton('Siguiente');
  await titulo(2);
  await dialogo.locator('#as-carpeta').fill(trabajo);
  await boton('Siguiente');
  await esperar(async () => (await dialogo.textContent()).includes('al volver a abrir Lince'));
  await boton('Siguiente');
  await titulo(3);
  assert.match(await dialogo.textContent(), /Claude Code \(claude\)/);
  if (process.env.CAPTURA_PUBLICA) await pag.screenshot({path: join(process.env.CAPTURA_PUBLICA, 'asistente.png')});
  await dialogo.locator('#as-implementador').selectOption('claude-opus');
  await boton('Siguiente');
  await titulo(4);
  await boton('Saltar');
  await titulo(5);
  await boton('Terminar');
  await dialogo.waitFor({state: 'detached'});

  const toml = readFileSync(propia, 'utf8');
  assert.match(toml, /carpeta = /, 'la carpeta elegida queda en el lince.toml del usuario');
  assert.ok(toml.includes('trabajo'));
  const config = await api('/api/config');
  assert.equal(config.prefs.apariencia.movimiento, 'reducido');
  assert.equal(config.toml.agentes.find(a => a.id === 'implementador').modelo_id, 'claude-opus');
  paso('asistente: animaciones, carpeta y modelo guardados; llaves y teléfono saltados');

  assert.equal((await api('/api/asistente')).pendiente, false);
  await pag.reload();
  await pag.waitForFunction(() => window.__lince?.M?.ok, null, {timeout: 40000});
  await dormir(1500);
  assert.equal(await dialogo.count(), 0, 'no vuelve a abrirse solo');
  await pag.evaluate(() => window.__lince.abrirConfiguracion('acerca'));
  await pag.getByRole('button', {name: 'Asistente de primer uso'}).click();
  await dialogo.waitFor({timeout: 15000});
  assert.ok(await dialogo.isVisible(), 'se reabre desde Configuración › Acerca de');
  await dialogo.locator('#as-mov').click(); // y queda por encima: se puede usar
  paso('no se repite solo y se reabre desde Configuración');

  assert.equal(huella(join(raiz, 'lince.toml')), delRepo, 'el lince.toml del repo no se tocó');
  assert.deepEqual(errores, [], 'errores de página: ' + errores.join(' | '));
  console.log('\nE2E primer uso OK');
  await fin(0);
} catch (e) {
  console.error('FALLÓ:', e.message);
  await fin(1);
}
