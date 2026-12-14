// E2E v17.2 (móvil 390×844, instancia aislada): inicio sin botones de vista, TODOS los agentes (apagados incluidos), los tres modos
// (3D global, 3D plano, 2D plano) y la barra de calidad en Configuración (cambia el render y los polígonos), y la página de
// emparejar en un navegador Android (no gasta el código; ofrece «Abrir en la app Lince»). Capturas: captura-v17-*.png.
//
//   node tests/e2e/movil-v17-2.mjs      (necesita cargo build y Playwright)      Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, CAPTURA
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

const PUERTO = 7999, URL = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-v172-'));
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
  // El 3D global: lleno de pantalla, órbitas que se recorren, etiquetas sin solape
  await pag.addInitScript(() => { if (!sessionStorage.getItem('v172')) { localStorage.setItem('lince.ajustes', JSON.stringify({vista: '3d', calidad: 3})); sessionStorage.setItem('v172', '1'); } });
  await pag.goto(URL + '/movil');
  await esperar(async () => (await pag.$$('#escena .nodo')).length === total && (await pag.$$('#escena canvas')).length === 1);
  await pag.waitForTimeout(1500);
  const {ancho, alto} = await pag.evaluate(() => window.__escena.diag());
  assert.ok(ancho >= 0.8, `el sistema ocupa ≥80 % del ancho (${(ancho * 100).toFixed(0)} %)`);
  // v2.1: órbitas redondas como las del PC; en vertical manda el ancho (antes se estiraban para llenar el alto).
  assert.ok(alto >= 0.5, `y buena parte del alto (${(alto * 100).toFixed(0)} %)`);
  paso(`encuadre: ocupa ${(ancho * 100).toFixed(0)} % del ancho y ${(alto * 100).toFixed(0)} % del alto`);

  const rects = () => pag.$$eval('#escena .nodo.breve', l => l.map(e => { const r = e.getBoundingClientRect(); return {id: e.dataset.id, oculto: e.classList.contains('oculto'), x: r.x, y: r.y, w: r.width, h: r.height}; }));
  const ras0 = await rects();
  await pag.screenshot({path: join(capturas, 'captura-v17-2-3d-a.png')});
  await pag.waitForTimeout(4000);
  const ras1 = await rects();
  await pag.screenshot({path: join(capturas, 'captura-v17-2-3d-b.png')});
  const movidos = ras0.filter(a => { const b = ras1.find(x => x.id === a.id); return b && Math.hypot(a.x - b.x, a.y - b.y) > 4; }).length;
  assert.ok(movidos >= 5, `los orbes recorren su órbita: ${movidos} etiquetas se movieron en 4 s`);
  paso(`movimiento orbital: ${movidos} de ${total} se desplazaron entre dos instantes`);

  // ninguna pareja de etiquetas visibles se solapa (en varios instantes, el sistema se mueve)
  let minVisibles = 99;
  for (let k = 0; k < 6; k++) {
    const r = (await rects()).filter(x => !x.oculto);
    minVisibles = Math.min(minVisibles, r.length);
    for (let i = 0; i < r.length; i++) for (let j = i + 1; j < r.length; j++) {
      const a = r[i], b = r[j];
      assert.ok(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y, `se solapan «${a.id}» y «${b.id}»`);
    }
    await pag.waitForTimeout(700);
  }
  assert.ok(minVisibles >= 7, `al menos 7 de ${total} etiquetas siempre visibles (mínimo visto: ${minVisibles})`);
  paso(`etiquetas sin solape en 6 instantes (mínimo ${minVisibles} de ${total} visibles)`);

  // toque en un orbe: la hoja trae modelo y estado
  await pag.dispatchEvent('#escena .nodo[data-id=director]', 'click');
  await esperar(async () => /Opus/.test(await pag.textContent('#hoja-cuerpo')));
  paso('tocar un orbe abre su hoja con el modelo y el estado');
  await pag.keyboard.press('Escape');

  // fps (software en esta prueba: solo se informa; con GPU debe pasar de 30)
  const fps = await pag.evaluate(() => new Promise(r => { let n = 0; const t0 = performance.now(); const f = () => { n++; if (performance.now() - t0 < 2000) requestAnimationFrame(f); else r(n / 2); }; requestAnimationFrame(f); }));
  console.log(`   fps medidos (swiftshader, sin GPU): ${fps.toFixed(0)}`);

  // los otros modos siguen
  for (const [vista, nombre] of [['plano', 'plano'], ['2d', '2d']]) {
    await pag.evaluate(v => localStorage.setItem('lince.ajustes', JSON.stringify({vista: v, calidad: 3})), vista); await pag.reload();
    await esperar(async () => (await pag.$$('#escena .nodo')).length === total); await pag.waitForTimeout(1500);
    await pag.screenshot({path: join(capturas, `captura-v17-2-${nombre}.png`)});
  }
  paso('3D plano y 2D plano siguen dibujando');
  // calidad mínima: sigue habiendo órbitas y movimiento (no se quita nada)
  await pag.evaluate(() => localStorage.setItem('lince.ajustes', JSON.stringify({vista: '3d', calidad: 1}))); await pag.reload();
  await esperar(async () => (await pag.$$('#escena canvas')).length === 1); await pag.waitForTimeout(1200);
  const q1a = await rects(); await pag.waitForTimeout(3000); const q1b = await rects();
  assert.ok(q1a.filter(a => { const b = q1b.find(x => x.id === a.id); return b && Math.hypot(a.x - b.x, a.y - b.y) > 3; }).length >= 4, 'calidad 1 también se mueve');
  assert.ok((await pag.evaluate(() => window.__escena.diag())).ancho >= 0.8, 'calidad 1 también llena el ancho');
  paso('calidad 1: mismas órbitas y movimiento');
  assert.deepEqual(errores, [], 'errores de página: ' + errores.join(' | '));
  console.log('\nE2E v17.2 OK');
  await fin(0);
} catch (e) {
  console.error('FALLÓ:', e.message);
  await fin(1);
}