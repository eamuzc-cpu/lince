// E2E v34: pestañas de documento. Doble clic abre el editor (Monaco), Ctrl+S guarda en el disco, un cambio externo
// aparece solo (en vivo), un HTML se ve a pantalla completa y volver a la pestaña del proyecto oculta los documentos.
//   node tests/e2e/editor.mjs [carpeta-de-fotos]      Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR
import {spawn} from 'node:child_process';
import {createServer} from 'node:http';
import {createRequire} from 'node:module';
import {existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const fotos = process.argv[2] ? resolve(process.argv[2]) : null;
if (fotos) mkdirSync(fotos, {recursive: true});
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'release', 'lince.exe');
const core = process.env.PLAYWRIGHT_CORE ?? [
  join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'),
  join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core'),
].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
const {chromium} = createRequire(import.meta.url)(core);
const dormir = ms => new Promise(r => setTimeout(r, ms));

const PUERTO = 7987, URL_ = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-editor-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto');
for (const d of [orq, proyecto, join(tmp, 'local'), join(tmp, 'casa')]) mkdirSync(d, {recursive: true});
mkdirSync(join(proyecto, 'estudio-video'), {recursive: true}); writeFileSync(join(proyecto, 'estudio-video', 'Estudio en Lince.lnk'), '');
writeFileSync(join(proyecto, 'app.py'), 'print(1)\n');
writeFileSync(join(proyecto, 'index.html'), '<!DOCTYPE html><title>Hola</title><h1 id="t">Hola desde el proyecto</h1>\n');
writeFileSync(join(orq, 'lince.toml'), `[servidor]\npuerto = ${PUERTO}\n[proyecto]\ncarpeta = ${JSON.stringify(proyecto)}
[[modelos]]\nid = "falso"\nnombre = "Falso"\ncomando = ["node", "-e", "console.log('ok')"]\nformato = "texto"\nentrada = "stdin"\npuede_dirigir = true\npuede_editar = true
[director]\nid = "director"\nnombre = "Director"\nmodelo_id = "falso"
[[agentes]]\nid = "implementador"\nnombre = "Implementador"\nmodelo_id = "falso"\nrol = "escribe"\n`);

const srv = spawn(exe, ['--sin-ventana'], {cwd: orq, env: {...process.env, USERPROFILE: join(tmp, 'casa'), LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let nav, fallos = 0;
const ok = (c, msg) => { console.log(`${c ? 'OK   ' : 'FALLA'} ${msg}`); if (!c) fallos++; };
try {
  for (const t0 = Date.now(); Date.now() - t0 < 30000;) { if (await fetch(URL_).then(r => r.ok, () => false)) break; await dormir(300); }
  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const ctx = await nav.newContext({viewport: {width: 1440, height: 900}});
  await ctx.addInitScript(() => { try { localStorage.setItem('lince.sin-aviso-carpeta', 'true'); } catch { /* el Estudio de verdad no se deja ver en el puerto de pruebas */ } });
  const pag = await ctx.newPage();
  const errores = []; pag.on('pageerror', e => errores.push(e.message));
  pag.on('dialog', d => d.accept());
  await pag.goto(URL_);
  await pag.waitForFunction(() => window.__lince?.M.ok && window.__lince.activa?.S.cargado, null, {timeout: 60000});
  await pag.keyboard.press('Escape');
  await pag.evaluate(() => window.__lince.mostrarModulo('arch'));
  await pag.waitForSelector('#arbol li[data-nombre="app.py"] > button', {timeout: 15000});

  // 0. El botón «Estudio» lo abre en una pestaña como las de código; pulsarlo otra vez la enfoca, no la duplica.
  const estudio = createServer((_, r) => r.end('estudio')).on('error', () => {}).listen(48780, '127.0.0.1'); // si ya corre el de verdad, sirve ese
  await pag.click('#btn-estudio');
  await pag.waitForSelector('#docs:not([hidden]) iframe[src="http://127.0.0.1:48780/"]', {timeout: 20000});
  await pag.click('#tabs .tab'); await pag.click('#btn-estudio');
  await pag.waitForSelector('#docs:not([hidden])');
  ok((await pag.locator('#tabs-doc .tab.doc .nom').allTextContents()).join() === 'Estudio', 'el botón Estudio abre una sola pestaña');
  await pag.click('#tabs-doc .tab.doc .x'); estudio.close();
  // 1. Doble clic → pestaña con Monaco y el contenido del disco.
  await pag.locator('#arbol li[data-nombre="app.py"] > button').first().dblclick();
  await pag.waitForSelector('#docs:not([hidden]) .monaco-editor', {timeout: 60000});
  const texto = () => pag.evaluate(() => window.monaco.editor.getEditors()[0].getModel().getValue());
  ok((await texto()) === 'print(1)\n', 'el editor muestra el archivo');
  ok(await pag.locator('#tabs-doc .tab.doc').count() === 1, 'aparece una pestaña al lado de la del proyecto');
  ok(await pag.evaluate(() => window.monaco.editor.getEditors()[0].getModel().getLanguageId()) === 'python', 'reconoce Python');

  // 2. Escribir + Ctrl+S → queda en el disco.
  await pag.locator('#docs .monaco-editor .view-lines').click();
  await pag.keyboard.press('Control+End'); await pag.keyboard.type('print(2)');
  await pag.waitForSelector('#tabs-doc .doc-sucio', {timeout: 5000});
  ok(true, 'marca «sin guardar» al escribir');
  await pag.keyboard.press('Control+s');
  for (let i = 0; i < 20 && !readFileSync(join(proyecto, 'app.py'), 'utf8').includes('print(2)'); i++) await dormir(250);
  ok(readFileSync(join(proyecto, 'app.py'), 'utf8') === 'print(1)\nprint(2)', 'Ctrl+S guarda en el disco');
  ok(await pag.waitForSelector('#tabs-doc .doc-sucio', {state: 'detached', timeout: 5000}).then(() => true, () => false), 'se quita la marca al guardar');
  if (fotos) await pag.screenshot({path: join(fotos, 'E1-editor.png')});

  // 3. En vivo: otro (un agente) cambia el archivo → el editor lo trae solo.
  mkdirSync(join(proyecto, 'estudio-video'), {recursive: true}); writeFileSync(join(proyecto, 'estudio-video', 'Estudio en Lince.lnk'), '');
writeFileSync(join(proyecto, 'app.py'), 'print(3)\n');
  for (let i = 0; i < 24 && (await texto()) !== 'print(3)\n'; i++) await dormir(250);
  ok((await texto()) === 'print(3)\n', 'un cambio externo aparece solo');

  // 4. HTML a pantalla completa desde el menú contextual.
  await pag.evaluate(() => window.__lince.mostrarModulo('arch'));
  await pag.locator('#tabs .tab').first().click();
  ok(await pag.locator('#docs').isHidden(), 'volver a la pestaña del proyecto oculta los documentos');
  await pag.locator('#arbol li[data-nombre="index.html"] > button').first().click({button: 'right'});
  await pag.locator('#menu-orbe button', {hasText: 'Ver página en pestaña'}).click();
  await pag.waitForSelector('#docs:not([hidden]) iframe.doc-web:not([hidden])', {timeout: 15000});
  const marco = pag.frameLocator('#docs iframe.doc-web:not([hidden])');
  ok((await marco.locator('#t').textContent({timeout: 15000})) === 'Hola desde el proyecto', 'el HTML se ve en su pestaña');
  ok(await pag.locator('#tabs-doc .tab.doc').count() === 2, 'dos pestañas de documento');
  if (fotos) await pag.screenshot({path: join(fotos, 'E2-web.png')});

  // 5. Cerrar con la ×.
  await pag.locator('#tabs-doc .tab.doc[aria-selected="true"] .x').click();
  ok(await pag.locator('#tabs-doc .tab.doc').count() === 1, 'la × cierra la pestaña');

  // 6. Tema por defecto: grafito.
  ok(await pag.evaluate(() => getComputedStyle(document.querySelector('#docs .monaco-editor .monaco-editor-background') ?? document.body).backgroundColor) === 'rgb(30, 34, 37)', 'el editor usa el tema grafito por defecto');

  // 7. Desde el chat: una ruta en el texto y otra en `código` se abren con un clic.
  await pag.locator('#tabs .tab').first().click();
  await pag.evaluate(() => { const L = window.__lince; L.mostrarModulo('chat'); L.procesar(L.activa, {t: 'chat', n: 90, de: 'usuario', texto: 'Listo: cambié ./app.py y revisa `index.html` por favor.', ts: Date.now(), sesion: L.activa.id}); });
  await pag.waitForSelector('#msgs .ruta-link[data-abrir="./app.py"]', {timeout: 5000});
  ok(await pag.locator('#msgs .ruta-link[data-abrir="index.html"]').count() === 1, 'el `código` con un nombre de archivo es clicable');
  await pag.locator('#msgs .ruta-link[data-abrir="./app.py"]').first().click();
  await pag.waitForSelector('#docs:not([hidden]) .monaco-editor', {timeout: 15000});
  ok(await pag.locator('#tabs-doc .tab.doc[aria-selected="true"] .nom').textContent() === 'app.py', 'la ruta del chat abre el archivo en su pestaña');
  if (fotos) await pag.screenshot({path: join(fotos, 'E3-desde-chat.png')});

  ok(!errores.length, 'sin errores de página' + (errores.length ? ': ' + errores.join(' | ') : ''));
} catch (e) { console.error('E2E editor FALLÓ:', e.message ?? e); fallos++; }
try { await nav?.close(); } catch { /* ya cerrado */ }
srv.kill(); await dormir(400);
try { rmSync(tmp, {recursive: true, force: true}); } catch { /* temporal */ }
console.log(fallos ? `E2E editor: ${fallos} falla(s)` : 'E2E editor: TODO OK');
process.exit(fallos ? 1 : 0);
