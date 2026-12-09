// E2E v16 (sin gastar cuota): validaciones del servidor (quién puede dirigir, borrar con override, apagar agentes) y la UI real:
// orbe apagado atenuado, botón Apagar/Encender del inspector, menú del orbe (clic derecho), chip del Director con respaldo,
// menú del Director y pestaña Modelos. Deja capturas-v16-*.png en CAPTURA (por defecto .equipo/).
//
//   node tests/e2e/modelos-v16.mjs      (necesita cargo build y Playwright)      Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, CAPTURA
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'debug', 'lince.exe');
const core = process.env.PLAYWRIGHT_CORE ?? [
  join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'),
  join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core'),
].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
const capturas = process.env.CAPTURA ?? join(raiz, '.equipo');
assert.ok(existsSync(exe) && core && navegador, 'faltan el exe, playwright-core o el navegador');
const {chromium} = createRequire(import.meta.url)(core);
const dormir = ms => new Promise(r => setTimeout(r, ms));

const PUERTO = 7997, URL = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-v16-'));
const proyecto = join(tmp, 'proyecto');
mkdirSync(proyecto, {recursive: true});
let toml = readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(proyecto)}`);
toml = toml.replace(/(\[director\][\s\S]*?)modelo_id\s*=\s*"[^"]*"\s*\r?\n(\s*respaldo_id\s*=\s*"[^"]*"\s*\r?\n)?/, '$1modelo_id = "opus-5-5"\n'); // Claude dirige; el respaldo sale del catálogo
writeFileSync(join(tmp, 'lince.toml'), toml);
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});

const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let nav = null;
const fin = async codigo => { try { await nav?.close(); } catch { /* ya cerrado */ } srv.kill(); await dormir(300); try { rmSync(tmp, {recursive: true, force: true}); } catch { /* temporal */ } process.exit(codigo); };
const paso = t => console.log('ok · ' + t);
const esperar = async (f, t = 8000) => { const t0 = Date.now(); while (Date.now() - t0 < t) { try { const v = await f(); if (v) return v; } catch { /* aún no */ } await dormir(100); } throw new Error('tiempo agotado esperando: ' + f.toString().slice(0, 140)); };
const api = async (m, ruta, cuerpo) => { const r = await fetch(URL + ruta, {method: m, headers: {'content-type': 'application/json'}, body: cuerpo ? JSON.stringify(cuerpo) : undefined}); return {estado: r.status, texto: await r.text()}; };

try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aún no escucha */ } await dormir(200); }
  const ses = JSON.parse((await api('GET', '/api/sesiones')).texto)[0].id;

  // 1. quién puede dirigir lo decide el servidor
  let r = await api('PUT', '/api/director/modelo', {modelo_id: 'haiku-5-5'});
  assert.equal(r.estado, 400, 'Haiku no dirige: ' + r.texto); assert.match(r.texto, /no puede ser Director/);
  r = await api('PUT', `/api/sesiones/${ses}/director`, {modelo_id: 'haiku-5-5'});
  assert.equal(r.estado, 400, 'el override de pestaña también se valida');
  r = await api('PUT', '/api/director/modelo', {modelo_id: 'opus-5-5', respaldo_id: 'mistral-large-4'});
  assert.equal(r.estado, 400, 'el respaldo del Director también tiene que poder dirigir');
  paso('puede_dirigir validado en el servidor (Director, pestaña y respaldo)');

  // 2. un modelo usado como Director propio de una pestaña no se borra
  r = await api('PUT', `/api/sesiones/${ses}/director`, {modelo_id: 'neon-xhigh'});
  assert.equal(r.estado, 200, r.texto);
  r = await api('DELETE', '/api/config/modelos/neon-xhigh');
  assert.equal(r.estado, 409, 'borrar con override: ' + r.texto); assert.match(r.texto, /pestaña/);
  await api('PUT', `/api/sesiones/${ses}/director`, {modelo_id: null});
  r = await api('DELETE', '/api/config/modelos/neon-xhigh');
  assert.equal(r.estado, 200, 'sin el override sí se borra: ' + r.texto);
  paso('borrar un modelo con override de pestaña da 409 y dice cuál');

  // 3. apagar y encender
  r = await api('PUT', '/api/config/puestos/director/activo', {activo: false});
  assert.equal(r.estado, 400); assert.match(r.texto, /Director no se puede apagar/);
  r = await api('PUT', '/api/config/puestos/scripts/activo', {activo: false});
  assert.equal(r.estado, 200, r.texto);
  const ag = JSON.parse((await api('GET', '/api/agentes')).texto);
  assert.equal(ag.agentes.find(a => a.id === 'scripts').activo, false);
  assert.equal(ag.director_respaldo?.modelo_id, 'neon-high', 'respaldo por defecto: Gemini');
  paso('apagar un puesto; el Director no se apaga; el respaldo visible en /api/agentes');
  let ultimoError = null;
  for (const a of ag.agentes.filter(a => !a.solo_lectura && a.activo && a.id !== 'director')) {
    r = await api('PUT', `/api/config/puestos/${a.id}/activo`, {activo: false});
    if (r.estado === 400) { ultimoError = r.texto; break; }
    assert.equal(r.estado, 200, r.texto);
  }
  assert.match(ultimoError ?? '', /ningún agente que edite/, 'no deja el equipo sin quien edite');
  paso('el servidor no deja apagar al último que edita');
  for (const a of ag.agentes.filter(a => !a.solo_lectura && a.id !== 'director')) await api('PUT', `/api/config/puestos/${a.id}/activo`, {activo: true});
  await api('PUT', '/api/config/puestos/scripts/activo', {activo: false});

  // 4. la UI
  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const ctx = await nav.newContext({viewport: {width: 1500, height: 900}});
  await ctx.addInitScript(() => localStorage.setItem('lince.sin-aviso-carpeta', 'true')); // sin el aviso de «carpeta con Lince»
  const pag = await ctx.newPage();
  const errores = []; pag.on('pageerror', e => errores.push(e.message));
  await pag.goto(URL);
  await pag.waitForFunction(() => window.__lince?.activa?.S.cargado, null, {timeout: 20000});
  const ev = e => pag.evaluate(e => { const l = window.__lince; l.procesar(l.activa, {...e, ts: Date.now(), sesion: l.activa.id}); }, e);
  await dormir(2500);
  const apagado = '.nodo3d.apagado, .nodo2d.apagado';
  await esperar(() => pag.$(apagado));
  assert.ok(await pag.$('#nb-scripts.apagado, .nodo2d.apagado[data-id=scripts]'), 'el orbe de «scripts» está atenuado y no desapareció');
  assert.match(await pag.textContent('#nb-scripts .ne, .nodo2d[data-id=scripts] span'), /apagado/);
  paso('el orbe apagado sigue en el mapa, atenuado y con la etiqueta «apagado»');

  // inspector: Encender
  await pag.dispatchEvent('#nb-scripts, .nodo2d[data-id=scripts]', 'click'); // el orbe se mueve: playwright no lo da por «estable»
  await esperar(async () => !(await pag.$eval('#i-pw', e => e.hidden)));
  assert.equal(await pag.textContent('#i-pw'), 'Encender');
  await pag.screenshot({path: join(capturas, 'captura-v16-1.png')});
  await pag.click('#i-pw');
  await esperar(async () => !(await pag.$(apagado)) );
  assert.equal(await pag.textContent('#i-pw'), 'Apagar');
  paso('el botón del inspector enciende y vuelve a «Apagar»');
  // menú del orbe: clic derecho → Apagar
  await pag.dispatchEvent('#nb-scripts, .nodo2d[data-id=scripts]', 'contextmenu', {clientX: 700, clientY: 400, bubbles: true, cancelable: true});
  await esperar(async () => !(await pag.$eval('#menu-orbe', e => e.hidden)));
  await pag.click('#menu-orbe button:has-text("Apagar")');
  await esperar(() => pag.$(apagado));
  paso('el menú del orbe (clic derecho) apaga');

  // chip y menú del Director con respaldo
  await ev({t: 'director_respaldo', activo: true, principal: 'Opus 5.5', modelo: 'Gemini 4 Neon (High)', modelo_id: 'neon-high', color: '#E59A38', motivo: 'forzado'});
  await esperar(() => pag.$('#chip-dir.respaldo'));
  assert.equal((await pag.textContent('#dir-nom')).trim(), 'Neon High');
  assert.equal(await pag.$eval('#dir-resp', e => e.hidden), false);
  await pag.click('#chip-dir');
  await esperar(async () => !(await pag.$eval('#menu-dir', e => e.hidden)));
  assert.match(await pag.textContent('#menu-dir'), /Ahora dirige Gemini 4 Neon \(High\)/);
  assert.match(await pag.textContent('#menu-dir'), /Si se acaba la cuota → Gemini 4 Neon \(High\)/);
  await pag.screenshot({path: join(capturas, 'captura-v16-2.png')});
  await pag.keyboard.press('Escape');
  await ev({t: 'director_respaldo', activo: false, principal: 'Opus 5.5', modelo: 'Opus 5.5', modelo_id: 'opus-5-5'});
  await esperar(async () => !(await pag.$('#chip-dir.respaldo')));
  paso('chip «respaldo», aviso en el menú y vuelta al principal');

  // pestaña Modelos
  await pag.evaluate(() => window.__lince.abrirConfiguracion('modelos'));
  await esperar(() => pag.$('.cfg-ag[data-id="neon-high"]'));
  await esperar(async () => /Si se acaba su cuota/.test(await pag.textContent('.cfg-resp')));
  await pag.waitForTimeout(400);
  await pag.screenshot({path: join(capturas, 'captura-v16-3.png')});
  paso('pestaña Modelos con estado por modelo y el respaldo del Director');

  assert.deepEqual(errores, [], 'errores de página: ' + errores.join(' | '));
  console.log('\nE2E v16 OK');
  await fin(0);
} catch (e) {
  console.error('FALLÓ:', e.message);
  await fin(1);
}
