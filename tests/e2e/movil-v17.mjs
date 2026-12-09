// E2E v17 (móvil 390×844, instancia aislada): inicio sin botones de vista, TODOS los agentes (apagados incluidos), los tres modos
// (3D global, 3D plano, 2D plano) y la barra de calidad en Configuración (cambia el render y los polígonos), y la página de
// emparejar en un navegador Android (no gasta el código; ofrece «Abrir en la app Lince»). Capturas: captura-v17-*.png.
//
//   node tests/e2e/movil-v17.mjs      (necesita cargo build y Playwright)      Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, CAPTURA
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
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

const PUERTO = 7998, URL = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-v17-'));
const proyecto = join(tmp, 'proyecto');
mkdirSync(proyecto, {recursive: true});
writeFileSync(join(tmp, 'lince.toml'), readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(proyecto)}`));
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});

const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let nav = null;
const fin = async codigo => { try { await nav?.close(); } catch { /* ya cerrado */ } srv.kill(); await dormir(300); try { rmSync(tmp, {recursive: true, force: true}); } catch { /* temporal */ } process.exit(codigo); };
const paso = t => console.log('ok · ' + t);
const esperar = async (f, t = 10000) => { const t0 = Date.now(); while (Date.now() - t0 < t) { try { const v = await f(); if (v) return v; } catch { /* aún no */ } await dormir(100); } throw new Error('tiempo agotado esperando: ' + f.toString().slice(0, 140)); };
const api = async (m, ruta, cuerpo) => { const r = await fetch(URL + ruta, {method: m, headers: {'content-type': 'application/json'}, body: cuerpo ? JSON.stringify(cuerpo) : undefined}); return {estado: r.status, texto: await r.text()}; };
const hash = b => createHash('sha1').update(b).digest('hex');

try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aún no escucha */ } await dormir(200); }
  await api('PUT', '/api/config/puestos/scripts/activo', {activo: false}); // un agente apagado: tiene que verse, atenuado
  const ag = JSON.parse((await api('GET', '/api/agentes')).texto);
  const total = ag.agentes.length;
  assert.equal(ag.agentes.find(a => a.id === 'scripts').activo, false);

  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const ctx = await nav.newContext({viewport: {width: 390, height: 844}, deviceScaleFactor: 2, isMobile: true, hasTouch: true});
  const pag = await ctx.newPage();
  const errores = []; pag.on('pageerror', e => errores.push(e.message));
  const abrir = async ajustes => {
    await pag.addInitScript(a => { if (!sessionStorage.getItem('v17')) { localStorage.setItem('lince.ajustes', JSON.stringify(a)); sessionStorage.setItem('v17', '1'); } }, ajustes);
    await pag.goto(URL + '/movil');
    await esperar(async () => (await pag.$$('#escena .nodo')).length === total);
    await pag.waitForTimeout(1200);
  };

  // 1. inicio limpio y todos los agentes
  await abrir({vista: '3d', calidad: 3, velocidad: 1});
  assert.equal((await pag.$$('.modos, [data-modo]')).length, 0, 'el inicio no tiene botones de vista');
  assert.equal((await pag.$$('#escena canvas')).length, 1, '3D global dibujando');
  assert.equal(await pag.$eval('#escena .nodo[data-id=scripts]', e => e.dataset.e), 'apagado', 'el apagado se ve, atenuado');
  paso(`inicio limpio: ${total} agentes (apagados incluidos), sin botones de vista, etiquetas con modelo`);
  const huella = {};
  huella['3d'] = hash(await pag.screenshot({path: join(capturas, 'captura-v17-3d.png')}));

  // 2. los otros dos modos
  await pag.evaluate(() => localStorage.setItem('lince.ajustes', JSON.stringify({vista: 'plano', calidad: 3, velocidad: 1}))); await pag.reload();
  await esperar(async () => (await pag.$$('#escena .nodo')).length === total && (await pag.$$('#escena canvas')).length === 1); await pag.waitForTimeout(1200);
  huella.plano = hash(await pag.screenshot({path: join(capturas, 'captura-v17-plano.png')}));
  await pag.evaluate(() => localStorage.setItem('lince.ajustes', JSON.stringify({vista: '2d', calidad: 3}))); await pag.reload();
  await esperar(async () => (await pag.$$('#escena .nodo')).length === total && (await pag.$$('#escena svg ellipse')).length === total - 1);
  assert.equal((await pag.$$('#escena canvas')).length, 0, '2D sin WebGL');
  huella['2d'] = hash(await pag.screenshot({path: join(capturas, 'captura-v17-2d.png')}));
  assert.equal(new Set(Object.values(huella)).size, 3, 'cada modo se ve distinto');
  paso(`3D global, 3D plano y 2D plano dibujan distinto; 2D tiene un anillo por agente (${total - 1})`);

  // 3. barra de calidad en Configuración: polígonos y render cambian en vivo
  await pag.evaluate(() => localStorage.setItem('lince.ajustes', JSON.stringify({vista: '3d', calidad: 3}))); await pag.reload();
  await esperar(async () => (await pag.$$('#escena canvas')).length === 1); await pag.waitForTimeout(800);
  await pag.click('#btn-ajustes');
  await esperar(() => pag.$('#previa canvas'));
  const poli = async () => Number((await pag.textContent('#poligonos')).match(/≈\s*([\d.\s]+)\s*polígonos/)[1].replace(/\D/g, ''));
  const poner = async n => pag.$eval('input[aria-label="Calidad gráfica"]', (e, v) => { e.value = v; e.dispatchEvent(new Event('input', {bubbles: true})); }, String(n));
  await poner(1); const p1 = await poli(); await pag.waitForTimeout(900);
  const previa1 = hash(await (await pag.$('#previa')).screenshot());
  await poner(5); const p5 = await poli(); await pag.waitForTimeout(1500);
  const previa5 = hash(await (await pag.$('#previa')).screenshot());
  assert.ok(p5 > p1 * 3, `más calidad, más polígonos (${p1} → ${p5})`);
  assert.notEqual(previa1, previa5, 'la vista previa cambia con la calidad');
  assert.equal(JSON.parse(await pag.evaluate(() => localStorage.getItem('lince.ajustes'))).calidad, 5, 'se guarda en el teléfono');
  await pag.screenshot({path: join(capturas, 'captura-v17-calidad.png')});
  paso(`calidad 1 → 5: ${p1} → ${p5} polígonos, la vista previa cambia y queda guardado`);
  const vistas = await pag.$$eval('input[name=vista]', l => l.map(i => i.value));
  assert.deepEqual(vistas, ['3d', 'plano', '2d'], 'tres modos y en ese orden');

  // 4. página de emparejar en un navegador Android: el código no se gasta solo
  const ctxA = await nav.newContext({viewport: {width: 390, height: 844}, userAgent: 'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 Chrome/126 Mobile Safari/537.36'});
  const pagA = await ctxA.newPage();
  const posts = []; pagA.on('request', r => { if (r.method() === 'POST') posts.push(r.url()); });
  await pagA.goto(URL + '/movil/emparejar?c=' + 'ab'.repeat(16));
  await esperar(async () => !(await pagA.$eval('#abrir-app', e => e.hidden)));
  await pagA.waitForTimeout(500);
  assert.deepEqual(posts, [], 'no canjeó el código por su cuenta');
  assert.equal(await pagA.url(), URL + '/movil/emparejar?c=' + 'ab'.repeat(16), 'sigue en la página (no fue a /movil)');
  assert.match(await pagA.textContent('#estado'), /vincula la app/);
  paso('en un navegador Android la página ofrece «Abrir en la app Lince» y no gasta el código');
  const al = JSON.parse((await api('GET', '/.well-known/assetlinks.json')).texto);
  assert.deepEqual(al, [], 'sin APK construido en esta carpeta: lista vacía');
  paso('/.well-known/assetlinks.json responde sin token');

  assert.deepEqual(errores, [], 'errores de página: ' + errores.join(' | '));
  console.log('\nE2E v17 OK');
  await fin(0);
} catch (e) {
  console.error('FALLÓ:', e.message);
  await fin(1);
}
