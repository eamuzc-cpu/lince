// E2E de la vista previa universal (v14). Levanta un Lince AISLADO (puerto, carpeta y datos temporales) con una carpeta de
// proyecto que tiene un HTML con CSS e imagen relativos, un SVG, un PDF, un WAV, Markdown y texto, y comprueba en un navegador real:
// que `<vista>` (evento `vista` del servidor) carga el HTML con su CSS desde el origen aislado, el marco de celular/tablet,
// el visor de cada tipo, «Pestaña completa», la recarga automática, los atajos del árbol y de la tarjeta, y que `../` se rechaza.
//
//   node tests/e2e/vista-previa.mjs        (necesita `cargo build --release` y Playwright)      Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, CAPTURA (carpeta de las capturas)
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'release', 'lince.exe');
const core = process.env.PLAYWRIGHT_CORE ?? [
  join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'),
  join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core'),
].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
const carpetaCapturas = process.env.CAPTURA ?? join(raiz, '.equipo');
assert.ok(existsSync(exe), `falta ${exe}: corre cargo build --release`);
assert.ok(core, 'no encuentro playwright-core: define PLAYWRIGHT_CORE');
assert.ok(navegador, 'no encuentro Edge ni Chrome: define NAVEGADOR');
const {chromium} = createRequire(import.meta.url)(core);
const dormir = ms => new Promise(r => setTimeout(r, ms));

const PUERTO = 7995, URL = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-vp-'));
const proyecto = join(tmp, 'proyecto');
for (const d of [proyecto, join(proyecto, 'web', 'img'), join(tmp, 'local')]) mkdirSync(d, {recursive: true});
const toml = readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(proyecto)}`);
writeFileSync(join(tmp, 'lince.toml'), toml);
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});
// --- el proyecto de prueba ---
writeFileSync(join(proyecto, 'web', 'index.html'), `<!doctype html><html lang="es"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Tienda</title>
<link rel="stylesheet" href="estilo.css"></head><body><h1>Mi tienda</h1><p>Abarrotes y más.</p><div class="cajas"><i></i><i></i><i></i></div><img id="foto" src="img/foto.png" alt="foto">
<script>document.title += ' · js'; window.anchoVista = innerWidth;</script></body></html>`);
writeFileSync(join(proyecto, 'web', 'estilo.css'), 'body{margin:0;padding:24px;font:18px system-ui;background:rgb(1,2,3);color:#eee}h1{color:rgb(229,154,56)}.cajas{display:flex;gap:10px}.cajas i{flex:1;height:60px;background:rgb(76,201,176);border-radius:8px}');
writeFileSync(join(proyecto, 'web', 'img', 'foto.png'), Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64'));
writeFileSync(join(proyecto, 'logo.svg'), '<svg xmlns="http://www.w3.org/2000/svg" width="240" height="160" viewBox="0 0 240 160"><rect width="240" height="160" rx="18" fill="#E59A38"/><circle cx="120" cy="80" r="44" fill="#0B0D0E"/></svg>');
writeFileSync(join(proyecto, 'doc.pdf'), '%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n');
const wav = Buffer.alloc(44 + 800, 128); // 0,1 s de silencio, 8 kHz, 8 bits
wav.write('RIFF', 0); wav.writeUInt32LE(36 + 800, 4); wav.write('WAVEfmt ', 8); wav.writeUInt32LE(16, 16); wav.writeUInt16LE(1, 20); wav.writeUInt16LE(1, 22);
wav.writeUInt32LE(8000, 24); wav.writeUInt32LE(8000, 28); wav.writeUInt16LE(1, 32); wav.writeUInt16LE(8, 34); wav.write('data', 36); wav.writeUInt32LE(800, 40);
writeFileSync(join(proyecto, 'tono.wav'), wav);
writeFileSync(join(proyecto, 'leeme.md'), '# Hola vista\n\nTexto con **negrita** y [un enlace](https://example.com).\n\n```js\nconsole.log(1)\n```\n');
writeFileSync(join(proyecto, 'nota.txt'), 'línea uno\nlínea dos\n');
writeFileSync(join(proyecto, '.env'), 'SECRETO=1\n');
mkdirSync(join(proyecto, '.git')); writeFileSync(join(proyecto, '.git', 'config'), '[core]\n');
writeFileSync(join(tmp, 'afuera.txt'), 'secreto de fuera');

const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let nav = null, ok = false;
const fin = async codigo => { try { await nav?.close(); } catch { /* ya cerrado */ } srv.kill(); await dormir(300); try { rmSync(tmp, {recursive: true, force: true}); } catch { /* temporal */ } process.exit(codigo); };
const paso = t => console.log('ok · ' + t);
const esperar = async (f, t = 8000) => { const t0 = Date.now(); while (Date.now() - t0 < t) { try { const v = await f(); if (v) return v; } catch { /* aún no */ } await dormir(100); } throw new Error('tiempo agotado esperando: ' + f.toString().slice(0, 120)); };

try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aún no escucha */ } await dormir(200); }
  await fetch(`${URL}/api/config/apariencia`, {method: 'PUT', headers: {'content-type': 'application/json'},
    body: JSON.stringify({velocidad_orbitas: 1, auto_rotacion: true, densidad_estrellas: 1, mostrar_etiquetas: true, tamano_fuente: 100, movimiento: 'animado'})});
  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const ctx = await nav.newContext({viewport: {width: 1500, height: 900}});
  await ctx.addInitScript(() => localStorage.setItem('lince.sin-aviso-carpeta', 'true')); // sin el aviso de «carpeta con Lince»
  const pag = await ctx.newPage();
  const errores = []; pag.on('pageerror', e => errores.push(e.message));
  await pag.goto(URL);
  await pag.waitForFunction(() => window.__lince?.activa?.S.cargado, null, {timeout: 20000});
  const id = await pag.evaluate(() => window.__lince.activa.id);
  const api = (r, o) => fetch(`${URL}/api/sesiones/${id}${r}`, o);
  const info = async ruta => api('/vista?ruta=' + encodeURIComponent(ruta));
  const enMarco = async (cond = f => f.url().includes('/__archivo/web/index.html')) => esperar(() => pag.frames().find(f => f !== pag.mainFrame() && cond(f)));
  const ev = e => pag.evaluate(e => { const l = window.__lince; l.procesar(l.activa, {...e, ts: Date.now(), sesion: l.activa.id}); }, e);

  // 1. La frontera: ../ , fuera de la sesión, claves y lo que no existe
  for (const mala of ['../afuera.txt', 'web/../../afuera.txt', '..\\afuera.txt', 'C:/Windows/win.ini', join(tmp, 'afuera.txt'), '.env', '.git/config', 'web/./../../afuera.txt']) {
    const r = await info(mala); assert.equal(r.status, 403, `«${mala}» debe dar 403 (dio ${r.status})`);
  }
  assert.equal((await info('web/no-existe.html')).status, 404);
  const d = await (await info('web/index.html')).json();
  assert.deepEqual([d.tipo, d.ruta, d.nombre], ['html', 'web/index.html', 'index.html']);
  assert.ok(new globalThis.URL(d.url).port !== String(PUERTO), 'el HTML sale de OTRO origen (puerto propio)');
  const base = new globalThis.URL(d.url).origin;
  for (const ruta of ['/__archivo/..%2f..%2flince.toml', '/__archivo/..%2fafuera.txt', '/__archivo/.env', '/__archivo/%2e%2e%2fafuera.txt', '/__archivo/C:/Windows/win.ini']) {
    const r = await fetch(base + ruta); assert.equal(r.status, 403, `${ruta} debe dar 403 (dio ${r.status})`); assert.ok(!(await r.text()).includes('secreto'), `${ruta} filtró datos`);
  }
  assert.equal((await fetch(`${base}/__archivo/web/estilo.css`)).headers.get('content-type'), 'text/css; charset=utf-8');
  paso('traversal, claves y fuera de la sesión → 403; inexistente → 404; el origen es otro puerto');

  // 2. El director abre la vista (evento `vista` del servidor, por SSE) en el celular
  await api('/vista', {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({ruta: 'web/index.html', dispositivo: 'celular'})}).then(r => assert.equal(r.status, 204));
  const f = await enMarco();
  await esperar(() => f.evaluate(() => document.readyState === 'complete'));
  const r1 = await f.evaluate(() => ({bg: getComputedStyle(document.body).backgroundColor, h1: getComputedStyle(document.querySelector('h1')).color, ancho: innerWidth, img: document.getElementById('foto').naturalWidth, js: document.title, caja: document.querySelector('.cajas i').getBoundingClientRect().height}));
  assert.equal(r1.bg, 'rgb(1, 2, 3)', 'el CSS relativo se aplica'); assert.equal(r1.h1, 'rgb(229, 154, 56)');
  assert.equal(r1.ancho, 390, 'modo celular = 390 px de ancho'); assert.ok(r1.img > 0, 'la imagen relativa carga'); assert.ok(r1.js.endsWith('· js'), 'el JS del HTML corre');
  assert.equal(await pag.evaluate(() => document.getElementById('pv-caja').dataset.d), 'celular');
  assert.equal(await pag.evaluate(() => document.getElementById('pv-disp').value), 'celular');
  assert.equal(await pag.evaluate(() => document.getElementById('pv-frame').clientWidth), 390, 'el iframe mide 390 px CSS (el marco se escala para caber)');
  assert.equal(await pag.evaluate(() => document.querySelector('.d-tab[aria-selected=true] .t')?.textContent !== undefined), true);
  await pag.waitForTimeout(400); await pag.screenshot({path: join(carpetaCapturas, 'captura-v14-1.png')});
  paso('<vista> abre el HTML con su CSS, imagen y JS en marco de celular (390 px)');

  // 3. El origen aislado: el HTML no puede tocar Lince
  const aislado = await f.evaluate(() => { let padre = 'ok', lince = 'ok'; try { void parent.document.title; padre = 'FUGA'; } catch { /* esperado */ } try { if (localStorage.getItem('lince.docks') !== null) lince = 'FUGA'; } catch { /* esperado */ } return {padre, lince, origen: location.origin}; });
  assert.deepEqual([aislado.padre, aislado.lince], ['ok', 'ok'], 'el HTML no ve el parent ni el storage de Lince');
  assert.notEqual(aislado.origen, URL);
  const api403 = await f.evaluate(async () => { try { return (await fetch('http://127.0.0.1:' + 7995 + '/api/sesiones')).type; } catch { return 'bloqueado'; } });
  assert.ok(['bloqueado', 'opaque'].includes(api403), 'la API de Lince no es legible desde el HTML (CORS): ' + api403);
  paso('el HTML corre en origen aislado: sin acceso al parent, al storage ni a la API de Lince');

  // 4. Dispositivos: tablet, rotación y escritorio
  await pag.selectOption('#pv-disp', 'tablet'); await esperar(async () => (await f.evaluate(() => innerWidth)) === 820);
  await pag.waitForTimeout(300); await pag.screenshot({path: join(carpetaCapturas, 'captura-v14-3.png')});
  await pag.click('#pv-rot'); await esperar(async () => (await f.evaluate(() => innerWidth)) === 1180);
  await pag.click('#pv-rot'); await pag.selectOption('#pv-disp', 'escritorio');
  await esperar(async () => (await f.evaluate(() => innerWidth)) === (await pag.evaluate(() => document.getElementById('pv-marco').clientWidth)) && (await pag.evaluate(() => document.getElementById('pv-caja').dataset.d)) === 'escritorio'); // llena el panel
  await pag.selectOption('#pv-disp', 'celular'); await esperar(async () => (await f.evaluate(() => innerWidth)) === 390);
  await pag.click('#pv-rot'); await esperar(async () => (await f.evaluate(() => innerWidth)) === 844); await pag.click('#pv-rot');
  paso('Escritorio / Tablet 820 / Celular 390 y rotación (1180, 844)');

  // 5. «Pestaña completa» pide la URL aislada correcta
  await pag.evaluate(() => { window.__abiertas = []; window.open = (u, ...r) => { window.__abiertas.push([u, ...r]); return null; }; });
  await pag.click('#pv-ext');
  assert.deepEqual(await pag.evaluate(() => window.__abiertas), [[d.url, '_blank', 'noopener']], 'abre la URL aislada del archivo');
  paso('«Pestaña completa» abre ' + d.url);

  // 6. Los demás tipos
  const abrir = async (ruta, disp = 'escritorio') => { assert.equal(await pag.evaluate(([r, d]) => window.__lince.abrirVista(r, d), [ruta, disp]), true, ruta); };
  await abrir('logo.svg');
  await esperar(async () => pag.evaluate(() => { const i = document.querySelector('#pv-otro img'); return i && i.naturalWidth === 240 && !document.getElementById('pv-otro').hidden; }));
  assert.equal(await pag.evaluate(() => document.getElementById('pv-frame').hidden), true, 'el iframe se oculta con una imagen');
  await pag.waitForTimeout(300); await pag.screenshot({path: join(carpetaCapturas, 'captura-v14-2.png')});
  await pag.click('#pv-otro .pv-img'); assert.equal(await pag.evaluate(() => document.querySelector('#pv-otro .pv-img').classList.contains('real')), true, 'clic = tamaño real');
  paso('imagen (SVG) en el visor, ajustar / tamaño real');
  const pdfResp = pag.waitForResponse(r => r.url().endsWith('/doc.pdf'));
  await abrir('doc.pdf'); const rp = await pdfResp;
  assert.equal(rp.status(), 200); assert.equal(rp.headers()['content-type'], 'application/pdf');
  assert.equal(await pag.evaluate(() => document.querySelector('#pv-otro iframe.pv-pdf')?.hasAttribute('sandbox')), false, 'el PDF va en un iframe sin sandbox (el visor de PDF no corre en uno)');
  paso('PDF servido como application/pdf en su iframe');
  await abrir('leeme.md');
  await esperar(() => pag.evaluate(() => document.querySelector('#pv-otro .pv-md h1')?.textContent === 'Hola vista'));
  assert.equal(await pag.evaluate(() => !!document.querySelector('#pv-otro .pv-md .md-codigo') || !!document.querySelector('#pv-otro .pv-md pre')), true);
  paso('Markdown renderizado con md.js');
  await abrir('nota.txt');
  await esperar(() => pag.evaluate(() => document.querySelector('#pv-otro pre.pv-txt')?.textContent.startsWith('línea uno')));
  paso('texto en <pre>');
  await abrir('tono.wav');
  await esperar(() => pag.evaluate(() => document.querySelector('#pv-otro audio')?.readyState >= 1));
  paso('audio nativo (WAV) carga sus metadatos');

  // 7. Recarga automática cuando cambia el archivo (evento `tocado`)
  await abrir('web/index.html');
  const f2 = await enMarco(); await esperar(() => f2.evaluate(() => document.readyState === 'complete'));
  writeFileSync(join(proyecto, 'web', 'estilo.css'), 'body{background:rgb(9,9,9);color:#fff}');
  await ev({t: 'tocado', n: 77001, ruta: 'web/estilo.css', accion: 'modificado', toque: {tipo: 'modificado', agente: await pag.evaluate(() => [...window.__lince.M.nodos.keys()][0] ?? 'x'), ts: Date.now(), veces: 1, ck: null}});
  await esperar(async () => { const fr = await enMarco(); return (await fr.evaluate(() => getComputedStyle(document.body).backgroundColor)) === 'rgb(9, 9, 9)'; }, 10000);
  paso('el HTML se recarga solo al cambiar su CSS');
  // 	ocado sale cuando el agente PIDE editar (antes del cambio): al terminar la orden se recarga otra vez
  writeFileSync(join(proyecto, 'web', 'estilo.css'), 'body{background:rgb(7,7,7);color:#fff}');
  const agT = await pag.evaluate(() => [...window.__lince.M.nodos.keys()][0]);
  await ev({t: 'resultado', n: 77002, orden_id: 77002, de: agT, ok: true, escribe: true, resumen: 'listo', texto: 'listo'});
  await esperar(async () => { const fr = await enMarco(); return (await fr.evaluate(() => getComputedStyle(document.body).backgroundColor)) === 'rgb(7, 7, 7)'; }, 10000);
  paso('y se recarga también al terminar la orden (resultado con escribe)');

  // 8. Atajos: 👁 y doble clic en el árbol de Archivos
  await pag.evaluate(() => window.__lince.mostrarModulo('arch'));
  await pag.waitForSelector('#arbol li[data-rel="leeme.md"] > .ver-prev', {state: 'attached'});
  await pag.evaluate(() => document.querySelector('#arbol li[data-rel="leeme.md"] > .ver-prev').click());
  await esperar(() => pag.evaluate(() => document.querySelector('#pv-otro .pv-md h1')?.textContent === 'Hola vista' && document.getElementById('pv-url').value === 'leeme.md'));
  await pag.evaluate(() => document.querySelector('#arbol li[data-rel="nota.txt"] > .ver-prev').click());
  await esperar(() => pag.evaluate(() => document.querySelector('#pv-otro pre.pv-txt')?.textContent.startsWith('línea uno')));
  paso('Archivos: el botón 👁 abre la vista previa');

  // 9. Chip «Ver en vista previa» en la tarjeta tras un resultado con HTML cambiado
  await pag.evaluate(() => document.getElementById('pv-cerrar').click());
  const ag = await pag.evaluate(() => [...window.__lince.M.nodos.keys()][0]);
  await ev({t: 'orden', n: 77010, orden_id: 77010, de: 'director', para: ag, texto: 'edita la web'});
  await ev({t: 'resultado', n: 77011, orden_id: 77010, de: ag, ok: true, escribe: true, resumen: 'listo', texto: 'listo', cambios: {n: 3, archivos: [{estado: 'M', ruta: 'web/index.html', mas: 2, menos: 1}], mas: 2, menos: 1}});
  await pag.evaluate(() => window.__lince.mostrarModulo('chat')); // la vista previa comparte cajón con el chat
await pag.waitForSelector('.llamada[data-orden="77010"] .ll-ver');
  await pag.evaluate(() => document.querySelector('.llamada[data-orden="77010"] .ll-ver').click());
  await enMarco();
  assert.equal(await pag.evaluate(() => document.getElementById('pv-url').value), 'web/index.html');
  paso('la tarjeta ofrece «Ver en vista previa» y lo abre');

  // 10. <vista ruta="dev"/>: sin dev server corriendo se ofrece iniciarlo, como siempre
  await api('/vista', {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({ruta: 'dev', dispositivo: 'tablet'})}).then(r => assert.equal(r.status, 204));
  await esperar(() => pag.evaluate(() => !document.getElementById('pv-setup').hidden && document.getElementById('pv-disp').value === 'tablet'));
  assert.match(await pag.evaluate(() => document.getElementById('pv-motivo').textContent + document.getElementById('pv-nota').textContent), /El director pidió ver la app/);
  paso('ruta="dev" muestra el arranque del dev server (con aprobación de comandos como hoy)');
  assert.equal((await api('/vista', {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({ruta: '../afuera.txt'})})).status, 403, 'POST con ../ → 403');

  assert.deepEqual(errores, [], 'errores de JS en la página');
  await nav.close(); nav = null; ok = true;
  console.log('E2E vista previa: todo bien');
} catch (e) {
  console.error('E2E vista previa FALLÓ:', e.message ?? e);
  try { console.error('modal abierto:', await nav?.contexts()[0]?.pages()[0]?.evaluate(() => document.querySelector('.modal')?.getAttribute('aria-label'))); } catch { /* sin página */ }
}
await fin(ok ? 0 : 1);
