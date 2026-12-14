// E2E v2.3 (móvil 390×844, instancia aislada): la pestaña Código. Abrir con un toque, buscar, editar con la barra de teclas, guardar
// sin cambiar los finales de línea, conflicto con el PC, borrador sin red, comparar, pedir a la IA y solo lectura. Corre por loopback:
// el permiso por dispositivo lo cubren las pruebas de Rust.   node tests/e2e/movil-v37.mjs   (LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, CAPTURA)
import {execFileSync, spawn} from 'node:child_process';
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
const PUERTO = 7994, URL = `http://127.0.0.1:${PUERTO}`;
const base = mkdtempSync(join(tmpdir(), 'lince-v37-')), tmp = join(base, 'lince'), proyecto = join(base, 'cafeteria'), home = join(base, 'home');
for (const d of [tmp, proyecto, home]) mkdirSync(d, {recursive: true});
writeFileSync(join(tmp, 'lince.toml'), readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(proyecto)}`));
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});
const crlf = 'function total(v) {\r\n  return v;\r\n}\r\n\r\n// precios\r\n// con IVA\r\n// y sin IVA\r\nconst fin = 1;\r\n', F = join(proyecto, 'src', 'caja.js');
mkdirSync(join(proyecto, 'src', 'api'), {recursive: true});
writeFileSync(F, crlf); writeFileSync(join(proyecto, 'src', 'api', 'boleta.js'), 'export const boleta = 1;\n'.repeat(40) + 'export const iva = 19;\n'); writeFileSync(join(proyecto, '.env'), 'CLAVE_SECRETA=1\n');
writeFileSync(join(proyecto, 'mixto.txt'), 'a\r\nb\n');
const git = (...a) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', '-c', 'core.autocrlf=false', ...a], {cwd: proyecto, encoding: 'utf8'});
git('init', '-q'); git('add', '-A', '-f'); git('commit', '-qm', 'base');
mkdirSync(join(tmp, 'local', 'Lince'), {recursive: true});
const DISP = join(tmp, 'local', 'Lince', 'dispositivos.json'); // como lo dejó una versión anterior: sin «editar»
writeFileSync(DISP, JSON.stringify({activo: false, dispositivos: [{id: 'd1', nombre: 'Mi teléfono', modelo: 'Prueba', hash: 'x', creado: 1, visto: Math.floor(Date.now() / 1000)}]}));
const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, HOME: home, USERPROFILE: home, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let nav = null;
const fin = async c => { try { await nav?.close(); } catch { /* cerrado */ } srv.kill(); await dormir(300); try { rmSync(base, {recursive: true, force: true}); } catch { /* temporal */ } process.exit(c); };
const paso = t => console.log('ok · ' + t);
const esperar = async (f, t = 20000) => { const t0 = Date.now(); while (Date.now() - t0 < t) { try { const v = await f(); if (v) return v; } catch { /* aún no */ } await dormir(100); } throw new Error('tiempo agotado: ' + f.toString().slice(0, 140)); };


try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aún no */ } await dormir(200); }
  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const ctx = await nav.newContext({viewport: {width: 390, height: 844}, deviceScaleFactor: 2, isMobile: true, hasTouch: true, serviceWorkers: 'block'});
  await ctx.addInitScript(() => { window.__csp = []; addEventListener('securitypolicyviolation', e => window.__csp.push(`${e.violatedDirective} ${e.blockedURI}`)); });
  const pag = await ctx.newPage(), errores = []; let pedidoCM = 0;
  pag.on('pageerror', e => errores.push(e.message)); pag.on('request', r => { if (r.url().includes('codemirror')) pedidoCM++; });
  const toast = t => esperar(() => pag.evaluate(x => !document.getElementById('toast').hidden && document.getElementById('toast').textContent.includes(x), t));
  const texto = () => pag.evaluate(() => window.__codigo.vista.state.doc.toString());
  const fila = t => pag.locator(`.cod-fila:has(span:text-is("${t}"))`);
  const tecla = n => pag.locator(`.ed-teclas button[aria-label="${n}"]`);
  const alFinal = n => pag.evaluate(l => { const v = window.__codigo.vista; v.dispatch({selection: {anchor: v.state.doc.line(l).to}}); v.focus(); }, n);
  const abierto = () => esperar(() => pag.evaluate(() => !!window.__codigo.vista));
  const cerrado = () => esperar(() => pag.evaluate(() => !window.__codigo.doc));
  await pag.goto(URL + '/movil'); await esperar(() => pag.evaluate(() => window.__escena && document.getElementById('conexion').dataset.e === 'verde'));
  assert.equal(pedidoCM, 0, 'el editor no se baja hasta abrir un archivo');

  await pag.tap('.tabs button[data-v="codigo"]'); await esperar(() => fila('src/').count());
  assert.equal(await pag.locator('.cod-fila:has-text(".env")').count(), 0, 'las claves ni se nombran');
  const anchos = await pag.$$eval('.tabs button', l => l.map(b => b.scrollWidth <= b.clientWidth + 1)); assert.ok(anchos.every(Boolean), 'las seis pestañas caben en 390 px');
  await pag.screenshot({path: join(capturas, 'captura-v37-carpeta.png')});
  await fila('src/').tap(); await esperar(() => fila('caja.js').count()); await fila('caja.js').tap(); await abierto();
  const caja = await pag.locator('.editor').boundingBox(); assert.ok(caja.width === 390 && caja.height === 844, 'a pantalla completa con un toque');
  paso('carpetas, sin claves a la vista, y un toque abre el archivo a pantalla completa');

  // Barra de teclas: escribe sin quitarle el foco al editor (el teclado no se cierra).
  await alFinal(2); await pag.keyboard.press('Enter'); await pag.keyboard.type('// nuevo');
  await tecla('Llave').tap(); assert.match(await texto(), /\/\/ nuevo\{/);
  assert.ok(await pag.evaluate(() => window.__codigo.vista.hasFocus), 'el foco sigue en el editor');
  await tecla('Deshacer').tap(); assert.doesNotMatch(await texto(), /\{\}?\n\}/);
  await pag.screenshot({path: join(capturas, 'captura-v37-editor.png')});
  if (!/\/\/ nuevo/.test(await texto())) { await alFinal(2); await pag.keyboard.press('Enter'); await pag.keyboard.type('// nuevo'); }
  await pag.locator('.ed-cab button:has-text("Guardar")').tap(); await toast('guardado en el PC');
  const enDisco = readFileSync(F, 'utf8'); assert.ok(enDisco.includes('// nuevo\r\n') && !/[^\r]\n/.test(enDisco), 'conserva CRLF: ' + JSON.stringify(enDisco));
  assert.match(git('diff', '--shortstat'), /1 insertion\(\+\)\s*$/, 'una sola línea cambiada');
  assert.deepEqual(await pag.evaluate(() => Object.keys(window.__codigo.borradores)), [], 'guardado: sin borrador');
  paso('editar con la barra y guardar cambia una sola línea, con sus finales de línea');

  // Conflicto: el PC cambió el archivo mientras el teléfono escribía.
  await alFinal(9); await pag.keyboard.type(' // del teléfono');
  writeFileSync(F, enDisco.replace('return v;', 'return v * 2;'));
  await pag.locator('.ed-cab button:has-text("Guardar")').tap(); await toast('cambió en el PC');
  assert.ok(readFileSync(F, 'utf8').includes('v * 2') && !readFileSync(F, 'utf8').includes('del teléfono'), 'no pisó lo del PC');
  await esperar(() => pag.locator('.cm-chunkButtons button:has-text("Usar lo del PC")').count()); await dormir(200);
  await pag.screenshot({path: join(capturas, 'captura-v37-conflicto.png')});
  // «Usar lo del PC» en el cambio de la línea del return; en el otro se deja lo mío.
  const trozos = await pag.locator('.cm-deletedChunk').count();
  const i = await pag.locator('.cm-deletedChunk').evaluateAll(l => l.findIndex(e => e.textContent.includes('v * 2')));
  await pag.locator('.cm-deletedChunk').nth(i).locator('button:has-text("Usar lo del PC")').tap(); await dormir(100);
  const unido = await texto(); assert.ok(unido.includes('v * 2'), 'trae lo del PC');
  assert.equal(trozos, 2); assert.ok(unido.includes('del teléfono'), 'y conserva lo mío');
  await pag.locator('.ed-cab button:has-text("Guardar")').tap();
  await esperar(() => readFileSync(F, 'utf8').replaceAll('\r\n', '\n') === unido);
  paso(`conflicto: no pisa nada, enseña ${trozos} cambio(s) y se elige en cada uno`);

  // Quedarse entero con lo del PC también cierra el conflicto.
  await esperar(() => pag.evaluate(() => !window.__codigo.doc.compara));
  await alFinal(1); await pag.keyboard.type(' // sobra'); writeFileSync(F, readFileSync(F, 'utf8').replace('function total(v)', 'function total(w)'));
  await pag.locator('.ed-cab button:has-text("Guardar")').tap(); await esperar(() => pag.locator('.cm-chunkButtons button:has-text("Usar lo del PC")').count());
  await pag.locator('.cm-chunkButtons button:has-text("Usar lo del PC")').first().tap(); await pag.locator('.ed-cab button:has-text("Guardar")').tap();

  // Comparar con el commit y cambio en vivo de un agente.
  await esperar(() => pag.evaluate(() => !window.__codigo.doc.compara));
  await pag.locator('.ed-cab button:has-text("Cambios")').tap(); await esperar(() => pag.locator('.cm-changedLine').count()); await dormir(200);
  await pag.screenshot({path: join(capturas, 'captura-v37-cambios.png')});
  await pag.locator('.ed-cab button:has-text("Cambios")').tap(); await esperar(async () => !(await pag.locator('.cm-changedLine').count()));
  writeFileSync(F, crlf + '// agente\r\n'); await esperar(async () => (await texto()).includes('// agente'), 8000);
  paso('compara con el último commit, y lo que escribe un agente aparece solo');

  // Pedir a la IA: guarda antes y manda el trozo elegido.
  const enviados = []; await pag.route('**/api/sesiones/*/mensaje', r => { enviados.push(r.request().postDataJSON()); return r.fulfill({status: 202}); });
  await pag.evaluate(() => { const v = window.__codigo.vista, l = v.state.doc.line(2); v.dispatch({selection: {anchor: l.from, head: l.to}}); });
  await tecla('Pedir a la IA').tap(); await pag.locator('#hoja textarea').fill('suma el IVA');
  await pag.screenshot({path: join(capturas, 'captura-v37-ia.png')});
  await pag.locator('#hoja button:has-text("Enviar")').tap(); await esperar(() => enviados.length === 1);
  assert.match(enviados[0].texto, /^suma el IVA\n\nArchivo `src\/caja\.js`, la línea 2\.\n\n```js\n  return v;\n```$/);
  await esperar(async () => !(await pag.locator('#hoja[open]').count()));
  paso('pedir a la IA manda el archivo, la línea y el código');

  // Sin red: queda el borrador, sobrevive a recargar y se guarda al volver.
  await pag.route('**/api/movil/codigo/**', r => r.abort());
  await alFinal(1); await pag.keyboard.type(' // en el metro'); await pag.locator('.ed-cab button:has-text("Guardar")').tap(); await toast('borrador');
  await pag.goBack(); await cerrado();
  assert.ok(!readFileSync(F, 'utf8').includes('metro'));
  await pag.unroute('**/api/movil/codigo/**'); await pag.reload(); await esperar(() => pag.evaluate(() => window.__codigo && document.getElementById('conexion').dataset.e === 'verde'));
  await pag.tap('.tabs button[data-v="codigo"]'); await pag.locator('.cod-fila.pend').tap(); await abierto();
  assert.ok((await texto()).includes('en el metro'), 'el borrador vuelve tras recargar');
  await pag.locator('.ed-cab button:has-text("Guardar")').tap(); await toast('guardado en el PC'); assert.ok(readFileSync(F, 'utf8').includes('en el metro'));
  await pag.locator('.ed-atras').tap(); await cerrado(); assert.equal(await pag.locator('.cod-fila.pend').count(), 0);
  paso('sin red queda el borrador, sobrevive a recargar y se guarda al volver; Atrás cierra el archivo');

  // Buscar por nombre y por texto.
  await pag.locator('.cod-buscar input').fill('bole'); await esperar(() => fila('boleta.js').count());
  await pag.locator('.cod-modos button:has-text("Por texto")').tap(); await pag.locator('.cod-buscar input').fill('clave_secreta'); await esperar(() => pag.locator('.cod-lista:has-text("Sin resultados")').count());
  await pag.locator('.cod-buscar input').fill('iva = 19'); await esperar(() => pag.locator('.cod-fila.mono').count()); await pag.locator('.cod-fila.mono').first().tap(); await abierto();
  assert.equal(await pag.evaluate(() => { const s = window.__codigo.vista.state; return s.doc.lineAt(s.selection.main.head).number; }), 41, 'abre en la línea encontrada');
  await pag.goBack(); await cerrado();
  paso('busca por nombre y por texto (sin revelar claves) y abre en la línea');

  // Solo lectura: por el archivo, y por el permiso apagado.
  await pag.locator('.cod-modos button:has-text("Por nombre")').tap(); await pag.locator('.cod-buscar input').fill('mixto'); await fila('mixto.txt').tap(); await abierto();
  assert.match(await pag.locator('.ed-aviso').textContent(), /Solo lectura: mezcla finales/); assert.equal(await pag.locator('.ed-cab button:has-text("Guardar"):visible').count(), 0);
  await pag.goBack(); await cerrado();
  await pag.route(/\/api\/movil\/codigo\/[^/]+$/, async r => { const x = await r.fetch(), d = await x.json(); return r.fulfill({json: {...d, editar: false}}); });
  await pag.tap('.tabs button[data-v="chat"]'); await pag.tap('.tabs button[data-v="codigo"]'); await dormir(400);
  await pag.locator('.cod-buscar input').fill('caja'); await fila('caja.js').tap(); await abierto();
  assert.match(await pag.locator('.ed-aviso').textContent(), /App móvil/);
  const antes = await texto(); await alFinal(1); await pag.keyboard.type('zzz'); assert.equal(await tecla('Llave').isVisible(), false, 'sin teclas de edición'); assert.equal(await texto(), antes, 'no se puede escribir');
  await pag.screenshot({path: join(capturas, 'captura-v37-lectura.png')});
  paso('solo lectura: dice por qué y cómo encenderlo');

  // Atrás de Android: hoja, después archivo, después el mapa, y recién ahí sale.
  const atras = () => pag.evaluate(() => window.__atras());
  await tecla('Pedir a la IA').tap(); await esperar(() => pag.locator('#hoja[open]').count());
  assert.equal(await atras(), true); assert.equal(await pag.locator('#hoja[open]').count(), 0); assert.ok(await pag.evaluate(() => !!window.__codigo.doc), 'primero la hoja');
  assert.equal(await atras(), true); await cerrado(); assert.equal(await atras(), true); assert.equal(await atras(), false, 'en el mapa, sale de la app');
  await pag.tap('.tabs button[data-v="codigo"]'); await fila('caja.js').tap(); await abierto();
  paso('Atrás cierra de a una cosa');

  // El permiso se enciende en el PC, en el dispositivo que ya estaba vinculado.
  const pc = await (await nav.newContext({viewport: {width: 1400, height: 900}})).newPage(); await pc.goto(URL); await pc.locator('#btn-config').click(); await pc.locator('.velo button', {hasText: /^App móvil$/}).first().click();
  const casilla = pc.locator('.cfg-disp label:has-text("Editar código desde este teléfono") input'); await casilla.waitFor(); assert.equal(await casilla.isChecked(), false, 'apagado de fábrica');
  await casilla.click(); await esperar(() => JSON.parse(readFileSync(DISP, 'utf8')).dispositivos[0].editar === true); await dormir(300);
  await casilla.scrollIntoViewIfNeeded(); await pc.screenshot({path: join(capturas, 'captura-v37-permiso-pc.png')});
  await casilla.click(); await esperar(() => JSON.parse(readFileSync(DISP, 'utf8')).dispositivos[0].editar === false); await pc.close();
  paso('el permiso se enciende y se apaga en el PC, sin desvincular el teléfono');

  // Horizontal y pantalla angosta: nada se sale.
  for (const [w, al] of [[844, 390], [320, 640]]) {
    await pag.setViewportSize({width: w, height: al}); await dormir(200);
    const r = await pag.evaluate(() => ({ancho: document.documentElement.scrollWidth, alto: document.querySelector('.ed-lienzo').clientHeight, g: document.querySelector('.ed-cab').scrollWidth <= innerWidth}));
    assert.ok(r.ancho <= w && r.alto > 180 && r.g, `${w}×${al}: ${JSON.stringify(r)}`);
  }
  paso('en horizontal y en 320 px sigue entero');
  assert.deepEqual(await pag.evaluate(() => window.__csp), [], 'cero violaciones de CSP');
  assert.deepEqual(errores, [], errores.join(' | '));
  console.log('\nTODO OK · movil-v37');
  await fin(0);
} catch (e) { console.error('FALLÓ:', e.stack ?? e); await fin(1); }
