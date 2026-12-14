// E2E v2.1 (móvil 390×844, instancia aislada): el teléfono monta la MISMA escena 3D del escritorio. Comprueba que se piden sus
// módulos, que las órbitas caben enteras, que los estados y las órdenes se dibujan, que el toque tiene margen de dedo y que
// fuera de la pestaña no se dibuja nada.   node tests/e2e/movil-v36.mjs   (LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, CAPTURA)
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
const {chromium} = createRequire(import.meta.url)(core);
const dormir = ms => new Promise(r => setTimeout(r, ms));
const PUERTO = 7993, URL = `http://127.0.0.1:${PUERTO}`;
const base = mkdtempSync(join(tmpdir(), 'lince-v36-')), tmp = join(base, 'lince'), proyecto = join(base, 'cafeteria'), home = join(base, 'home');
for (const d of [tmp, proyecto, home]) mkdirSync(d, {recursive: true});
writeFileSync(join(tmp, 'lince.toml'), readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(proyecto)}`));
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});
const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, HOME: home, USERPROFILE: home, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let nav = null;
const fin = async c => { try { await nav?.close(); } catch { /* cerrado */ } srv.kill(); await dormir(300); try { rmSync(base, {recursive: true, force: true}); } catch { /* temporal */ } process.exit(c); };
const paso = t => console.log('ok · ' + t);
const esperar = async (f, t = 20000) => { const t0 = Date.now(); while (Date.now() - t0 < t) { try { const v = await f(); if (v) return v; } catch { /* aún no */ } await dormir(100); } throw new Error('tiempo agotado: ' + f.toString().slice(0, 140)); };

try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aún no */ } await dormir(200); }
  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const ctx = await nav.newContext({viewport: {width: 390, height: 844}, deviceScaleFactor: 2, isMobile: true, hasTouch: true, serviceWorkers: 'block'});
  // Se cuentan los cuadros dibujados por WebGL para saber si la escena se detiene.
  await ctx.addInitScript(() => {
    localStorage.setItem('lince.ajustes', JSON.stringify({calidad: 4})); window.__csp = [];
    addEventListener('securitypolicyviolation', e => window.__csp.push(`${e.violatedDirective} ${e.blockedURI}`));
    window.__dib = 0; const o = WebGL2RenderingContext.prototype.drawElements; WebGL2RenderingContext.prototype.drawElements = function (...a) { window.__dib++; return o.apply(this, a); };
  });
  const pag = await ctx.newPage(), errores = [], pedidos = new Set();
  pag.on('pageerror', e => errores.push(e.message)); pag.on('request', r => pedidos.add(new globalThis.URL(r.url()).pathname));
  await pag.goto(URL + '/movil');
  await esperar(() => pag.evaluate(() => window.__escena?.diag()?.triangulos > 0));
  for (const m of ['/sistema-solar.js', '/hijos.js', '/motas3d.js', '/asteroides.js', '/assets/espacio/cielo.webp']) assert.ok(pedidos.has(m), `usa el módulo del escritorio ${m}`);
  assert.ok(!pedidos.has('/assets/espacio/cielo-8k.webp'), 'el cielo de 8K nunca se baja en el teléfono');
  paso('misma escena que el PC: sus módulos y su cielo, sin el de 8K');

  const d = await pag.evaluate(() => window.__escena.diag());
  assert.ok(d.ancho >= .8 && d.ancho <= 1 && d.alto <= 1, `órbitas enteras dentro de la pantalla (${(d.ancho * 100).toFixed(0)} × ${(d.alto * 100).toFixed(0)} %)`);
  paso(`encuadre: ${(d.ancho * 100).toFixed(0)} % del ancho y ${(d.alto * 100).toFixed(0)} % del alto; ${d.dibujos} dibujos y ${Math.round(d.triangulos / 1000)} mil triángulos por cuadro`);

  const ids = await pag.$$eval('#escena .nodo.breve', l => l.map(e => e.dataset.id).filter(x => x !== 'director'));
  await pag.evaluate(([a, b, c]) => { const e = window.__escena; e.estado('director', 'activo'); e.estado(a, 'activo'); e.estado(b, 'activo'); e.estado(c, 'esperando'); e.pulso(a, false); e.pulso(b, false); e.escribe(a, 'caja.js'); }, ids);
  await esperar(() => pag.locator('.arch-et:has-text("caja.js")').count());
  await dormir(350); await pag.screenshot({path: join(capturas, 'captura-v36-trabajando.png')});
  await pag.evaluate(([a, b]) => { window.__escena.pulso(a, true); window.__escena.pulso(b, true, true); }, ids);
  await dormir(1500); await pag.screenshot({path: join(capturas, 'captura-v36-reposo.png')});
  paso('órdenes, archivo tocado, resultado y fallo se dibujan');

  // Toque con margen de dedo: 18 px al lado del Director también cuenta.
  const c = await pag.evaluate(() => { const r = document.getElementById('escena').getBoundingClientRect(); return {x: r.left + r.width / 2, y: r.top + r.height / 2}; });
  await pag.touchscreen.tap(c.x + 18, c.y);
  await esperar(() => pag.locator('#hoja[open]').count());
  await pag.locator('#hoja-x').click();
  paso('tocar cerca de un orbe abre su hoja');
  // Toque real sobre una etiqueta: una sola hoja, la suya.
  await esperar(async () => !(await pag.locator('#hoja[open]').count()));
  const et = await pag.evaluate(() => { const e = [...document.querySelectorAll('#escena .nodo.breve:not(.oculto)')].find(x => x.dataset.id !== 'director' && getComputedStyle(x).opacity > .9), r = e.getBoundingClientRect(); window.__clics = 0; e.addEventListener('click', () => window.__clics++); return {n: e.textContent.trim(), x: r.x + r.width / 2, y: r.y + r.height / 2}; });
  await pag.touchscreen.tap(et.x, et.y);
  await esperar(() => pag.locator('#hoja[open]').count()); await dormir(300);
  assert.equal(await pag.evaluate(() => window.__clics), 1, 'un toque en la etiqueta = un solo clic');
  await pag.locator('#hoja-x').click();
  paso('tocar una etiqueta abre su hoja una sola vez');

  // v2.2: desde la hoja de un agente se le guía (a través del Director) y un aviso tocado abre lo que anuncia.
  const enviados = [];
  await pag.route('**/api/sesiones/*/mensaje', r => { enviados.push(r.request().postDataJSON()); return r.fulfill({status: 202}); });
  await pag.evaluate(id => document.querySelector(`#escena .nodo[data-id="${id}"]`).click(), ids[0]);
  await pag.locator('#hoja button:has-text("Guiar")').click();
  await pag.locator('#hoja textarea').fill('no cambies la base');
  await pag.locator('#hoja button:has-text("Enviar")').click();
  await esperar(() => enviados.length === 1);
  assert.match(enviados[0].texto, /^Para .+: no cambies la base$/);
  await esperar(async () => !(await pag.locator('#hoja[open]').count()));
  paso('Guiar a un agente manda la indicación con su nombre');
  await pag.evaluate(id => { location.hash = `aviso=agente:${id}`; }, ids[1]);
  await esperar(() => pag.locator('#hoja[open] button:has-text("Guiar")').count());
  assert.equal(await pag.evaluate(() => location.hash), '', 'el aviso no se vuelve a abrir al recargar');
  await pag.locator('#hoja-x').click();
  await pag.evaluate(() => { location.hash = 'aviso=turno'; });
  await esperar(() => pag.locator('.tabs button[data-v="chat"][aria-current=page]').count());
  await pag.evaluate(() => { location.hash = 'aviso=agente:../../x'; }); await dormir(200);
  assert.equal(await pag.locator('#hoja[open]').count(), 0, 'un aviso mal formado no abre nada');
  await pag.click('.tabs button[data-v="mapa"]'); await dormir(300);
  paso('tocar un aviso abre el agente o el chat que anuncia');

  await pag.click('.tabs button[data-v="chat"]'); await dormir(300);
  const n0 = await pag.evaluate(() => window.__dib); await dormir(800);
  assert.equal(await pag.evaluate(() => window.__dib), n0, 'fuera del Observatorio no se dibuja nada');
  paso('en otra pestaña el 3D se detiene');
  assert.deepEqual(await pag.evaluate(() => window.__csp), [], 'cero violaciones de CSP');
  assert.deepEqual(errores, [], errores.join(' | '));
  console.log('\nTODO OK · movil-v36');
  await fin(0);
} catch (e) { console.error('FALLÓ:', e.message ?? e); await fin(1); }
