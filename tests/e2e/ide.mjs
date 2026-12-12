// E2E v35: herramientas del editor. Un clic abre el archivo; rutas del chat de otra carpeta; abrir rápido; buscar; comparar;
// Prettier, Ruff y Emmet; pedir a la IA; autoría; vista previa de Markdown y terminal (con el origen ajeno rechazado).
//   node tests/e2e/ide.mjs [carpeta-de-fotos]      Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR
import {execFileSync, spawn} from 'node:child_process';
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

const PUERTO = 7986, URL_ = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-ide-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto');
for (const d of [join(orq, 'notas'), join(proyecto, 'src', 'web'), join(tmp, 'local'), join(tmp, 'casa')]) mkdirSync(d, {recursive: true});
const en = (n, t) => writeFileSync(join(proyecto, n), t);
en('src/caja.js', 'const total=1\nfunction  cobrar( a,b ){return a+b}\n');
en('src/web/pagina.html', '<!DOCTYPE html>\n<title>Hola</title>\n<body>\n</body>\n');
en('malo.py', 'import os\nx=1\n');
en('LEEME.md', '# Título del proyecto\n\nHola **mundo**\n');
writeFileSync(join(orq, 'notas', 'plan.md'), '# Plan de otra carpeta\n');
mkdirSync(join(tmp, 'suelta')); writeFileSync(join(tmp, 'suelta', 'ESPEC-7.md'), '# Espec absoluta\n'); writeFileSync(join(orq, 'notas', 'solo-nombre.md'), '# Solo el nombre\n');
const git = (...a) => execFileSync('git', ['-c', 'user.name=Ana', '-c', 'user.email=ana@local', ...a], {cwd: proyecto, stdio: 'ignore'});
git('init', '-q'); git('add', '-A'); git('commit', '-qm', 'primer commit');
writeFileSync(join(orq, 'lince.toml'), `[servidor]\npuerto = ${PUERTO}\n[proyecto]\ncarpeta = ${JSON.stringify(proyecto)}
[[modelos]]\nid = "falso"\nnombre = "Falso"\ncomando = ["node", "-e", "console.log('ok')"]\nformato = "texto"\nentrada = "stdin"\npuede_dirigir = true\npuede_editar = true
[director]\nid = "director"\nnombre = "Director"\nmodelo_id = "falso"
[[agentes]]\nid = "implementador"\nnombre = "Implementador"\nmodelo_id = "falso"\nrol = "escribe"\n`);

const srv = spawn(exe, ['--sin-ventana'], {cwd: orq, env: {...process.env, USERPROFILE: join(tmp, 'casa'), LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let nav, pag, fallos = 0;
const ok = (c, msg) => { console.log(`${c ? 'OK   ' : 'FALLA'} ${msg}`); if (!c) fallos++; };
try {
  for (const t0 = Date.now(); Date.now() - t0 < 30000;) { if (await fetch(URL_).then(r => r.ok, () => false)) break; await dormir(300); }
  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const ctx = await nav.newContext({viewport: {width: 1440, height: 900}});
  await ctx.addInitScript(() => localStorage.setItem('lince.sin-aviso-carpeta', 'true'));
  pag = await ctx.newPage();
  const errores = []; pag.on('pageerror', e => errores.push(e.message));
  pag.on('dialog', d => d.accept());
  await pag.goto(URL_);
  await pag.waitForFunction(() => window.__lince?.M.ok && window.__lince.activa?.S.cargado, null, {timeout: 60000});
  await pag.keyboard.press('Escape');
  const foto = n => fotos && pag.screenshot({path: join(fotos, n + '.png')});
  const texto = () => pag.evaluate(() => window.monaco.editor.getEditors().find(e => e.getContainerDomNode().classList.contains('doc-ed')).getModel()?.getValue());
  const activo = () => pag.locator('#tabs-doc .tab.doc[aria-selected="true"] .nom').textContent();
  const espera = async (f, ms = 15000) => { for (const t0 = Date.now(); Date.now() - t0 < ms;) { if (await f().catch(() => false)) return true; await dormir(150); } return false; };
  const barra = t => pag.locator('.doc-barra button', {hasText: t}).first();
  const proyectoTab = () => pag.locator('#tabs .tab').first().click();

  // 1. Un solo clic en el árbol abre a pantalla completa.
  await pag.evaluate(() => window.__lince.mostrarModulo('arch'));
  await pag.waitForSelector('#arbol li[data-nombre="LEEME.md"] > button', {timeout: 15000});
  await pag.locator('#arbol li[data-nombre="LEEME.md"] > button').first().click();
  await pag.waitForSelector('#docs:not([hidden]) .monaco-editor', {timeout: 60000});
  ok(await activo() === 'LEEME.md', 'un clic en el árbol abre el archivo a pantalla completa');

  // 2. Markdown al lado.
  await barra('Vista previa').click();
  ok(await pag.locator('.doc-md h1').textContent() === 'Título del proyecto', 'vista previa de Markdown al lado');
  await foto('I1-markdown');

  // 3. Rutas del chat: solo el nombre de algo en una subcarpeta, y un archivo de otra carpeta (solo lectura).
  await proyectoTab();
  const chat = (n, t) => pag.evaluate(([n, t]) => { const L = window.__lince; L.mostrarModulo('chat'); L.procesar(L.activa, {t: 'chat', n, de: 'usuario', texto: t, ts: Date.now(), sesion: L.activa.id}); }, [n, t]);
  await chat(90, 'Edité `caja.js` y leí notas/plan.md');
  await pag.locator('#msgs .ruta-link[data-abrir="caja.js"]').click();
  ok(await espera(async () => await activo() === 'caja.js'), 'solo el nombre: lo encuentra en su subcarpeta');
  await proyectoTab();
  await pag.locator('#msgs .ruta-link[data-abrir="notas/plan.md"]').click();
  ok(await espera(async () => await activo() === 'plan.md' && (await texto()).includes('Plan de otra carpeta')), 'un archivo de otra carpeta también se abre');
  ok(await pag.locator('.doc-aviso', {hasText: 'solo lectura'}).isVisible(), 'y avisa que es solo lectura');
  await foto('I2-fuera');
  // Las formas que fallaban: ruta absoluta con «/» a una carpeta que no es de ninguna sesión, y solo el nombre en otra carpeta.
  const abs = join(tmp, 'suelta', 'ESPEC-7.md').replaceAll('\\', '/');
  await proyectoTab(); await chat(95, `Leí ${abs} y \`solo-nombre.md\``);
  await pag.locator(`#msgs .ruta-link[data-abrir="${abs}"]`).click();
  ok(await espera(async () => await activo() === 'ESPEC-7.md' && (await texto()).includes('Espec absoluta')), 'ruta absoluta C:/… fuera de toda sesión');
  await proyectoTab(); await pag.locator('#msgs .ruta-link[data-abrir="solo-nombre.md"]').click();
  ok(await espera(async () => await activo() === 'solo-nombre.md'), 'solo el nombre, en otra carpeta');
  await proyectoTab();
  await chat(91, 'Creé `no-existe.js`');
  await pag.locator('#msgs .ruta-link[data-abrir="no-existe.js"]').click();
  { const si = await espera(async () => (await pag.locator('#toast').textContent()).includes('No encontré «no-existe.js»')); ok(si, 'si no existe, lo dice claro'); if (!si) await foto('FALLO-no-existe'); }

  // 4. Abrir rápido.
  await pag.keyboard.press('Control+p');
  await pag.locator('.paleta-q').fill('pagina');
  await espera(async () => (await pag.locator('.paleta li').count()) === 1);
  await foto('I3-abrir');
  await pag.keyboard.press('Enter');
  ok(await espera(async () => await activo() === 'pagina.html'), 'Ctrl+P abre por el nombre');

  // 5. Emmet.
  const escribir = async (sel, t) => { await pag.evaluate(l => { const e = window.monaco.editor.getEditors().find(e => e.getContainerDomNode().classList.contains('doc-ed')); e.setPosition({lineNumber: l, column: 99}); e.focus(); }, sel); await pag.keyboard.type(t, {delay: 25}); };
  await escribir(3, '\nul>li*3');
  await dormir(600); await pag.keyboard.press('Tab');
  ok(await espera(async () => ((await texto()).match(/<li>/g) ?? []).length === 3, 4000), 'Emmet expande ul>li*3');

  // 6. Buscar en el proyecto.
  await pag.keyboard.press('Control+Shift+F');
  await pag.locator('.paleta-q').fill('cobrar');
  ok(await espera(() => pag.locator('.paleta .pd', {hasText: 'src/caja.js:2'}).isVisible()), 'Ctrl+Mayús+F encuentra el texto');
  await foto('I4-buscar');
  await pag.keyboard.press('Enter');
  ok(await espera(async () => await activo() === 'caja.js' && await pag.evaluate(() => window.monaco.editor.getEditors().find(e => e.getContainerDomNode().classList.contains('doc-ed')).getPosition().lineNumber) === 2), 'y salta a la línea');

  // 7. Autoría.
  await barra('Autoría').click();
  ok(await espera(async () => (await pag.locator('.ed-autoria').allTextContents()).join('').replace(/\u00a0/g, ' ').includes('primer commit')), 'autoría de la línea del cursor');
  await foto('I5-autoria');

  // 8. Prettier, guardar y comparar lado a lado.
  await barra('Ordenar').click();
  ok(await espera(async () => (await texto()) === 'const total = 1;\nfunction cobrar(a, b) {\n  return a + b;\n}\n'), 'Prettier ordena el JavaScript');
  await pag.locator('#docs .doc-ed:not([hidden])').click(); await pag.keyboard.press('Control+s');
  await espera(async () => readFileSync(join(proyecto, 'src/caja.js'), 'utf8').includes('const total = 1;'));
  await barra('Cambios').click();
  ok(await espera(async () => /\d+ cambio/.test(await pag.locator('.doc-aviso').first().textContent())), 'compara con el último commit');
  ok(await pag.evaluate(() => { const d = window.monaco.editor.getDiffEditors()[0].getModel(); return d.original.getValue().includes('const total=1') && d.modified.getValue().includes('const total = 1;') && d.modified.getLanguageId() === 'javascript'; }), 'antes a la izquierda, después a la derecha');
  await dormir(500); await foto('I6-comparar');

  // 9. Python: Ruff avisa y ordena.
  await pag.evaluate(() => window.__lince.EDITOR.abrirArchivo('malo.py'));
  ok(await espera(() => pag.evaluate(() => window.monaco.editor.getModelMarkers({owner: 'ruff'}).some(x => x.code === 'F401'))), 'Ruff marca el import sin usar');
  await barra('Ordenar').click();
  ok(await espera(async () => (await texto()).includes('x = 1')), 'Ruff ordena el Python');
  await foto('I7-python');

  // 10. Pedir a la IA sobre la selección: se guarda antes y llega el trozo con su archivo y líneas.
  await pag.evaluate(() => { const e = window.monaco.editor.getEditors().find(e => e.getContainerDomNode().classList.contains('doc-ed')); e.setSelection({startLineNumber: 1, startColumn: 1, endLineNumber: 1, endColumn: 5}); e.focus(); });
  await pag.keyboard.press('Control+i');
  await pag.locator('.doc-ia input').fill('quita lo que no se usa'); await foto('I8-ia');
  const [pedido] = await Promise.all([pag.waitForRequest(r => r.url().endsWith('/mensaje')), pag.keyboard.press('Enter')]);
  const enviado = pedido.postDataJSON().texto;
  ok(enviado.startsWith('quita lo que no se usa') && enviado.includes('`malo.py`, la línea 1') && enviado.includes('```python\nimport os\n```'), 'el pedido lleva archivo, línea y código');
  ok(readFileSync(join(proyecto, 'malo.py'), 'utf8').includes('x = 1'), 'y lo sin guardar se guardó antes');

  // 10b. Tarjeta de una orden: ± compara el antes y el después de ese checkpoint.
  const sid = await pag.evaluate(() => window.__lince.activa.id);
  const foto1 = execFileSync('git', ['rev-parse', 'HEAD'], {cwd: proyecto}).toString().trim();
  git('add', '-A'); git('commit', '-qm', 'orden'); git('update-ref', `refs/lince/checkpoints/${sid}/7`, foto1); git('update-ref', `refs/lince/despues/${sid}/7`, 'HEAD');
  en('src/caja.js', 'otra cosa posterior\n');
  await proyectoTab();
  await pag.evaluate(() => { const L = window.__lince, s = L.activa.id, ts = Date.now(); L.mostrarModulo('chat');
    L.procesar(L.activa, {t: 'orden', n: 92, orden_id: 92, de: 'director', para: 'implementador', texto: 'ordena la caja', ts, sesion: s});
    L.procesar(L.activa, {t: 'herramienta', n: 93, orden_id: 92, de: 'implementador', nombre: 'Edit', detalle: 'src/caja.js', ts, sesion: s});
    L.procesar(L.activa, {t: 'resultado', n: 94, orden_id: 92, de: 'implementador', ok: true, escribe: true, resumen: 'listo', texto: 'listo', ts, sesion: s, cambios: {n: 7, archivos: [{estado: 'M', ruta: 'src/caja.js', mas: 4, menos: 2}], mas: 4, menos: 2}}); });
  await pag.locator('.ll-archivos .ll-dif').last().click();
  await pag.waitForSelector('.doc-leng:text("orden 7")', {timeout: 15000});
  ok(await espera(() => pag.evaluate(() => { const d = window.monaco.editor.getDiffEditors()[0]?.getModel(); return d?.original.getValue().includes('const total=1') && d.modified.getValue().includes('const total = 1;'); })), '± compara el antes y el después de esa orden');
  await proyectoTab(); await foto('I8b-tarjeta');
  await pag.locator('.ll-archivos .ruta-link').last().click();
  ok(await espera(async () => await activo() === 'caja.js'), 'el archivo de la tarjeta se abre con un clic');

  // 11. Terminal.
  await pag.locator('#ide-term').click();
  await pag.waitForSelector('.doc-term .xterm-screen', {timeout: 15000}); await dormir(2500);
  await pag.keyboard.type('Set-Content t.txt ("hola" + (20+3))'); await pag.keyboard.press('Enter');
  ok(await espera(async () => readFileSync(join(proyecto, 't.txt'), 'utf8').includes('hola23'), 20000), 'la terminal ejecuta en la carpeta del proyecto');
  await foto('I9-terminal');
  await pag.keyboard.type('exit'); await pag.keyboard.press('Enter');
  ok(await espera(async () => (await pag.locator('.doc-term').count()) === 0), 'con «exit» se cierra su pestaña');
  // Una página del proyecto (otro origen) no puede abrir una consola.
  await pag.evaluate(() => window.__lince.EDITOR.abrirWeb('src/web/pagina.html'));
  await espera(async () => pag.frames().some(f => f.url().includes('pagina.html')));
  const ajeno = await pag.frames().find(f => f.url().includes('pagina.html')).evaluate(([p, s]) => new Promise(r => { const w = new WebSocket(`ws://127.0.0.1:${p}/api/sesiones/${s}/ide/terminal?cols=80&filas=24`); w.onopen = () => r('abrió'); w.onerror = () => r('rechazado'); }), [PUERTO, await pag.evaluate(() => window.__lince.activa.id)]);
  ok(ajeno === 'rechazado', 'otro origen no puede abrir una terminal');
  const leido = await pag.frames().find(f => f.url().includes('pagina.html')).evaluate(([p, r]) => fetch(`http://127.0.0.1:${p}/api/ide/externo?ruta=${encodeURIComponent(r)}`).then(x => x.text()).catch(() => 'bloqueado'), [PUERTO, abs]);
  ok(leido === 'bloqueado', 'ni leer archivos de fuera de la sesión');
  ok((await (await fetch(`${URL_}/api/ide/externo?ruta=${encodeURIComponent(abs)}`)).text()).includes('Espec absoluta'), '(y la ruta probada sí responde a la propia app)');

  // 12. Configuración › Atajos: están los nuevos y se pueden cambiar.
  await proyectoTab();
  const abrirAtajos = async () => { await pag.locator('#btn-config').click(); await pag.locator('.velo button', {hasText: /^Atajos$/}).first().click(); await pag.waitForSelector('.cfg-atajo'); };
  await abrirAtajos();
  const fila = n => pag.locator('.cfg-atajo', {hasText: n}).locator('.kbd');
  const ve = []; for (const n of ['Abrir un archivo por su nombre', 'Buscar en todo', 'Abrir una terminal', 'Pedir a la IA', 'Ordenar el código']) ve.push(await fila(n).textContent());
  ok(ve.join(' ') === 'Ctrl+P Ctrl+Shift+F Ctrl+Ñ Ctrl+I Alt+Shift+F', 'los atajos del editor están en Configuración');
  await foto('I10-atajos'); await pag.locator('.cfg-atajo.fijo').last().scrollIntoViewIfNeeded(); await foto('I11-atajos-fijos');
  const guardarCfg = () => pag.locator('.cfg-acciones button', {hasText: /^Guardar$/}).click();
  await fila('Abrir un archivo por su nombre').click(); await pag.keyboard.press('Control+b');
  let puts = 0; pag.on('request', r => { if (r.method() === 'PUT') puts++; });
  await guardarCfg(); await dormir(400);
  ok(puts === 0 && await pag.locator('.cfg-conf .no').count() === 1, 'una combinación repetida no se guarda');
  await fila('Abrir un archivo por su nombre').click(); await pag.keyboard.press('Control+Shift+P');
  const [resp] = await Promise.all([pag.waitForResponse(r => r.url().endsWith('/api/config/atajos')), guardarCfg()]);
  ok(resp.ok(), 'se guardan (Ctrl+Ñ incluido)');
  await dormir(500); for (let i = 0; i < 3 && await pag.locator('.velo').count(); i++) { await pag.keyboard.press('Escape'); await dormir(400); }
  await pag.keyboard.press('Control+p'); await dormir(300);
  ok(await pag.locator('.paleta-q').count() === 0, 'la combinación anterior deja de actuar');
  await pag.keyboard.press('Control+Shift+P');
  ok(await espera(() => pag.locator('.paleta-q').isVisible(), 4000), 'y la nueva funciona enseguida'); await pag.keyboard.press('Escape');
  await pag.evaluate(() => document.body.dispatchEvent(new KeyboardEvent('keydown', {key: 'ñ', code: 'Semicolon', ctrlKey: true, bubbles: true, cancelable: true})));
  ok(await espera(async () => (await pag.locator('.doc-term').count()) === 1), 'Ctrl+Ñ abre la terminal');
  await pag.evaluate(() => window.__lince.EDITOR.abrirArchivo('src/caja.js')); await espera(async () => await activo() === 'caja.js');
  await pag.evaluate(() => { const e = window.monaco.editor.getEditors().find(e => e.getContainerDomNode().classList.contains('doc-ed')); e.setValue('let  a=1'); e.focus(); });
  await pag.keyboard.press('Shift+Alt+F');
  ok(await espera(async () => (await texto()).trim() === 'let a = 1;'), 'Alt+Shift+F ordena el código');
  ok(!errores.length, 'sin errores de página' + (errores.length ? ': ' + errores.join(' | ') : ''));
} catch (e) { console.error('E2E ide FALLÓ:', e.message ?? e); fallos++; if (fotos) await pag?.screenshot({path: join(fotos, 'FALLO.png')}).catch(() => {}); }
try { await nav?.close(); } catch { /* ya cerrado */ }
srv.kill(); await dormir(400);
try { rmSync(tmp, {recursive: true, force: true}); } catch { /* temporal */ }
console.log(fallos ? `E2E ide: ${fallos} falla(s)` : 'E2E ide: TODO OK');
process.exit(fallos ? 1 : 0);
