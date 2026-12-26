// E2E v21 (móvil 412×915, bóveda sintética): los cinco cerebros del móvil (orbes, archivos, memoria, historial y mcp),
// el buscador, la ficha con «Leer», los recortes de la API y el interruptor de lectura. Nada de datos reales:
// HOME y USERPROFILE falsos, ~900 notas .md temporales, hechos de ejemplo y tres conversaciones en lince.db.
//
//   node tests/e2e/movil-v21.mjs      (necesita cargo build y Playwright)
// Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, CAPTURA
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {DatabaseSync} from 'node:sqlite';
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

const PUERTO = 7996, URL = `http://127.0.0.1:${PUERTO}`;
const base = mkdtempSync(join(tmpdir(), 'lince-v21-'));
const tmp = join(base, 'lince'), vault = join(base, 'boveda'), home = join(base, 'home');
for (const d of [tmp, vault, home]) mkdirSync(d, {recursive: true});
mkdirSync(capturas, {recursive: true});
writeFileSync(join(tmp, 'lince.toml'), readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(vault)}`));
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});

/* ---------- bóveda sintética (nunca datos reales) ---------- */
const escribir = (ruta, texto) => { mkdirSync(dirname(ruta), {recursive: true}); writeFileSync(ruta, texto); };
const CARPETAS = ['carpeta', 'proyectos', 'diario', 'temas'];
const LLAVE = 'nvapi-' + 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmn'; // 40 letras, falsa
const HECHO1 = 'Guarda los hechos en guia-memoria.md';
const HECHO2 = 'Las pruebas van en tests/e2e';
for (const c of CARPETAS) {
  for (let i = 0; i < 225; i++) {
    const nom = 'nota-' + String(i).padStart(3, '0') + '.md';
    const sig = 'nota-' + String((i + 1) % 225).padStart(3, '0') + '.md';
    const otra = CARPETAS[(CARPETAS.indexOf(c) + 1) % CARPETAS.length];
    escribir(join(vault, c, nom), `# ${c} nota ${i}\n\nNota sintética ${i} de ${c}. Enlaza con [[${sig}]] y con [[${otra}/nota-000]].\n`);
  }
}
// Una nota de 100 KB: la lectura desde la API tiene que recortarla a 64 KB.
let grande = '# Nota grande\n\n';
const relleno = 'Relleno sintetico para superar los cien kilobytes de la nota grande.\n';
while (Buffer.byteLength(grande, 'utf8') < 100 * 1024) grande += relleno;
escribir(join(vault, 'carpeta', 'grande.md'), grande);
// Una credencial falsa: su valor completo no puede salir por la API.
escribir(join(vault, 'temas', 'credenciales.md'), `# Credenciales de prueba\n\nLa llave falsa es ${LLAVE}\n`);
escribir(join(vault, 'CLAUDE.md'), '# Reglas del proyecto\n\nAntes de tocar nada, lee [la guía](carpeta/nota-000.md).\n\n- nada de credenciales en claro\n');
escribir(join(vault, '.lince', 'proyecto.md'),
  `- [2026-12-01] ${HECHO1} <!-- lince: Director 2026-12-01 10:00 s=s1 -->\n- [2026-12-02] ${HECHO2} <!-- lince: Director 2026-12-02 11:00 -->\n`);

// Respuesta falsa de MCP para el navegador (el servidor de prueba no habla con MCP de verdad).
const SERVIDORES = [
  {nombre: 'local', estado: 'ok', agentes: ['implementador'], herramientas: [{nombre: 'leer', usos: 12}]},
  {nombre: 'git', estado: 'fallo', agentes: ['implementador'], herramientas: [{nombre: 'estado', usos: 4}]},
  {nombre: 'nube', estado: 'auth', agentes: ['implementador'], herramientas: [{nombre: 'publicar', usos: 1}]},
];

const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, HOME: home, USERPROFILE: home, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let nav = null;
const fin = async codigo => { try { await nav?.close(); } catch { /* ya cerrado */ } srv.kill(); await dormir(300); try { rmSync(base, {recursive: true, force: true}); } catch { /* temporal */ } process.exit(codigo); };
const paso = t => console.log('ok · ' + t);
const esperar = async (f, t = 20000) => { const t0 = Date.now(); while (Date.now() - t0 < t) { try { const v = await f(); if (v) return v; } catch { /* aún no */ } await dormir(100); } throw new Error('tiempo agotado esperando: ' + f.toString().slice(0, 140)); };
const api = async (m, ruta, cuerpo) => { const r = await fetch(URL + ruta, {method: m, headers: {'content-type': 'application/json'}, body: cuerpo ? JSON.stringify(cuerpo) : undefined}); return {estado: r.status, texto: await r.text()}; };

try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aún no escucha */ } await dormir(200); }
  const sesiones = JSON.parse((await api('GET', '/api/sesiones')).texto);
  const sesion = (Array.isArray(sesiones) ? sesiones : sesiones?.sesiones ?? [])[0];
  assert.ok(sesion?.id, 'hay una sesión para consultar la API');
  const q = `sesion=${encodeURIComponent(sesion.id)}`;

  // Tres conversaciones en la base de la instancia de prueba (igual que constelacion.mjs).
  const dbRuta = join(tmp, 'memoria', 'lince.db');
  await esperar(() => existsSync(dbRuta), 20000);
  const db = new DatabaseSync(dbRuta);
  const ahora = Date.now(), dia = 86400000;
  const conv = db.prepare('INSERT INTO conversaciones (id, sesion_id, titulo, carpeta, creada, actualizada, estado) VALUES (?, ?, ?, ?, ?, ?, ?)');
  const ev = db.prepare('INSERT INTO eventos (conversacion_id, seq, ts, tipo, de, texto, payload_json) VALUES (?, ?, ?, ?, ?, ?, ?)');
  const SEMILLA = [['h1', 'Arreglar la guía', 20, 'ok'], ['h2', 'Revisar el destino', 9, 'ok'], ['h3', 'Contadores de la tienda', 4, 'interrumpida']];
  for (const [id, titulo, hace, estado] of SEMILLA) {
    const ts = ahora - hace * dia;
    conv.run(id, sesion.id, titulo, join(vault, 'carpeta'), ts, ts + 1000, estado);
    let seq = 1;
    for (const [de, texto] of [['usuario', `Pedido: ${titulo}`], ['director', 'Hecho.']]) ev.run(id, seq++, ts, 'chat', de, texto, JSON.stringify({t: 'chat', de, texto, n: seq, ts}));
    ev.run(id, seq++, ts, 'tocado', null, null, JSON.stringify({t: 'tocado', ruta: 'carpeta/nota-000.md', toque: {tipo: 'modificado', agente: 'implementador'}, n: seq, ts}));
  }
  db.close();
  paso('bóveda sintética y 3 conversaciones sembradas');

  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const ctx = await nav.newContext({viewport: {width: 412, height: 915}, deviceScaleFactor: 2, isMobile: true, hasTouch: true, serviceWorkers: 'block'});
  await ctx.addInitScript(() => {
    localStorage.setItem('lince.sin-aviso-carpeta', 'true');
    // Solo en la primera carga: calidad 3. En la segunda ponemos calidad 1 a mano.
    if (!sessionStorage.getItem('v21')) { localStorage.setItem('lince.ajustes', JSON.stringify({calidad: 3})); sessionStorage.setItem('v21', '1'); }
  });
  const pag = await ctx.newPage();
  const errores = [];
  pag.on('pageerror', e => errores.push(e.message));
  let mcpInterceptado = false;
  await pag.route('**/api/movil/cerebro/mcp*', r => {
    mcpInterceptado = true;
    return r.fulfill({status: 200, contentType: 'application/json', body: JSON.stringify({sector: 'mcp', leer: true, servidores: SERVIDORES})});
  });

  const diag = () => pag.evaluate(() => { try { return window.__cerebros?.diag?.() ?? null; } catch { return null; } });
  const elemento = () => pag.evaluate(() => window.__cerebros.elementos());
  const activo = s => pag.evaluate(s => {
    const b = document.querySelector(`#sectores button[data-s="${s}"]`);
    return !!b && (b.classList.contains('activo') || b.getAttribute('aria-selected') === 'true' || b.getAttribute('aria-current') === 'page' || b.dataset.activo === 'true' || b.getAttribute('aria-pressed') === 'true');
  }, s);
  const comprobarDiag = (d, s) => {
    assert.equal(d.sector, s, `el cerebro activo es «${s}»`);
    assert.ok(Number.isFinite(d.nodos) && d.nodos > 0, `«${s}» dibuja nodos (${d.nodos})`);
    assert.ok('visible' in d, `«${s}» informa cuántos se ven`);
    assert.ok('sel' in d, `«${s}» informa la selección`);
  };
  const comprobarElementos = els => {
    assert.ok(Array.isArray(els) && els.length > 0, 'elementos() devuelve la lista dibujada');
    for (const e of els.slice(0, 8)) {
      assert.equal(typeof e.i, 'number', 'cada elemento trae su índice');
      assert.equal(typeof e.titulo, 'string');
      assert.ok('id' in e, 'cada elemento trae su id');
      assert.ok([0, 1, 2].includes(e.tipo), `tipo 0/1/2 (${e.tipo})`);
    }
  };
  const irSector = async s => {
    await pag.locator('#btn-sector').tap(); await pag.locator(`#sectores button[data-s="${s}"]`).tap();
    return esperar(async () => { const d = await diag(); return d && d.sector === s && d.nodos > 0 ? d : null; }, 40000);
  };
  const abrirFicha = async texto => {
    await pag.locator('#cerebro-buscar').fill(texto);
    await esperar(async () => (await pag.$$('#cerebro-resultados button')).length > 0, 20000);
    await pag.locator('#cerebro-resultados button').first().tap();
    await pag.locator('#hoja').waitFor({state: 'visible', timeout: 15000});
    return esperar(async () => (await pag.textContent('#hoja-tit'))?.trim() || null, 15000);
  };
  const cerrarHoja = async () => { try { await pag.locator('#hoja-x').tap({timeout: 2000}); } catch { await pag.keyboard.press('Escape'); } await dormir(300); };

  await pag.goto(URL + '/movil');
  await esperar(() => pag.$('#sectores button[data-s="orbes"]'), 30000);
  await esperar(() => pag.evaluate(() => !!window.__cerebros?.diag), 30000);

  // FASE · orbes (activo al abrir; sus elementos y coordenadas de pantalla)
  assert.equal(await activo('orbes'), true, 'al abrir, el sector orbes está activo');
  assert.equal((await diag()).sector, null, 'en Órbitas no hay ningún cerebro cargado');
  await pag.waitForTimeout(1500);
  await pag.screenshot({path: join(capturas, 'captura-v21-orbes.png')});
  paso('inicio en Órbitas, sin cerebro cargado');

  // FASE · archivos con calidad 3: no se recorta; se mide fps y se prueba buscador → ficha → leer
  const dArch = await irSector('archivos');
  comprobarDiag(dArch, 'archivos');
  // Toque real sobre una estrella: abre su ficha.
  const tocable = await pag.evaluate(() => {
    const c = window.__cerebros, lienzo = document.getElementById('cerebro-lienzo');
    for (const e of c.elementos()) {
      if (e.tipo !== 1) continue;
      const q = c.enPantalla(e.i);
      if (q && lienzo.contains(document.elementFromPoint(q.x, q.y))) return q;
    }
    return null;
  });
  assert.ok(tocable, 'hay una estrella a la vista');
  await pag.touchscreen.tap(tocable.x, tocable.y);
  await pag.locator('#hoja').waitFor({state: 'visible', timeout: 15000});
  assert.ok((await diag()).sel >= 0, 'tocar una estrella la selecciona');
  await cerrarHoja();
  // Volver a Órbitas libera el cerebro, y entrar de nuevo lo vuelve a armar.
  await pag.locator('#btn-sector').tap(); await pag.locator('#sectores button[data-s="orbes"]').tap();
  await esperar(async () => (await diag()).sector === null && (await diag()).nodos === 0);
  assert.equal(await pag.$$eval('#cerebro-lienzo canvas', l => l.length), 0, 'sin lienzo 3D del cerebro en Órbitas');
  await irSector('archivos');
  const info3 = await esperar(async () => { const t = await pag.textContent('#cerebro-info'); return t && t.trim() ? t : null; }, 20000);
  assert.ok(!/mostrando/i.test(info3), `con calidad 3 y 900 notas no se recorta: ${info3}`);
  await pag.waitForTimeout(800);
  await pag.screenshot({path: join(capturas, 'captura-v21-archivos.png')});
  const elsArch = await elemento();
  comprobarElementos(elsArch);
  const fps = await pag.evaluate(() => new Promise(r => { let n = 0; const t0 = performance.now(); const f = () => { n++; if (performance.now() - t0 < 3000) requestAnimationFrame(f); else r(n / 3); }; requestAnimationFrame(f); }));
  console.log(`   fps ≈ ${fps.toFixed(0)} en archivos (3 s, software; solo se informa)`);
  const tituloFicha = await abrirFicha('grande');
  assert.ok(tituloFicha, 'tocar un resultado abre #hoja con #hoja-tit');
  await pag.locator('#btn-leer').tap();
  await esperar(async () => (await pag.$$('#hoja-cuerpo .nota-texto')).length > 0, 20000);
  const leido = (await pag.locator('#hoja-cuerpo .nota-texto').first().textContent())?.trim() ?? '';
  assert.ok(leido.length > 0, 'al tocar #btn-leer aparece .nota-texto en #hoja-cuerpo');
  await pag.screenshot({path: join(capturas, 'captura-v21-ficha.png')});
  paso(`archivos: ${dArch.nodos} nodos; ficha «${tituloFicha}» leída (${leido.length} caracteres)`);
  await cerrarHoja();

  // FASE · memoria, historial y mcp
  const dMem = await irSector('memoria');
  comprobarDiag(dMem, 'memoria');
  await pag.waitForTimeout(700);
  await pag.screenshot({path: join(capturas, 'captura-v21-memoria.png')});
  paso(`memoria: ${dMem.nodos} nodos`);

  const dHist = await irSector('historial');
  comprobarDiag(dHist, 'historial');
  await pag.waitForTimeout(700);
  await pag.screenshot({path: join(capturas, 'captura-v21-historial.png')});
  paso(`historial: ${dHist.nodos} nodos`);

  const dMcp = await irSector('mcp');
  comprobarDiag(dMcp, 'mcp');
  assert.equal(mcpInterceptado, true, 'la ruta **/api/movil/cerebro/mcp* se intercepta');
  await pag.waitForTimeout(700);
  await pag.screenshot({path: join(capturas, 'captura-v21-mcp.png')});
  paso(`mcp: ${dMcp.nodos} nodos (${SERVIDORES.length} servidores)`);

  // FASE · segunda carga con calidad 1: el aviso de recorte
  await pag.evaluate(() => localStorage.setItem('lince.ajustes', JSON.stringify({calidad: 1})));
  await pag.reload();
  await esperar(() => pag.$('#sectores button[data-s="archivos"]'), 30000);
  await esperar(() => pag.evaluate(() => !!window.__cerebros?.diag), 30000);
  const dQ1 = await irSector('archivos');
  comprobarDiag(dQ1, 'archivos');
  const info1 = await esperar(async () => { const t = await pag.textContent('#cerebro-info'); return t && t.toLowerCase().includes('mostrando 600 de') ? t : null; }, 30000);
  paso(`calidad 1: «${info1.trim()}»`);

  // FASE · la API no filtra rutas, claves internas ni la llave; la nota se recorta a 64 KB
  const clavesProhibidas = new Set(['raiz', 'abs', 'obsidian', 'destino']);
  const rutasBoveda = [...new Set([vault, vault.replaceAll('\\', '/')])].map(x => x.toLowerCase());
  const recorrer = (v, claves, cadenas) => {
    if (Array.isArray(v)) { for (const x of v) recorrer(x, claves, cadenas); return; }
    if (v && typeof v === 'object') { for (const [k, x] of Object.entries(v)) { claves.push(k); recorrer(x, claves, cadenas); } return; }
    if (typeof v === 'string') cadenas.push(v);
  };
  for (const s of ['archivos', 'memoria', 'historial', 'mcp']) {
    const r = await api('GET', `/api/movil/cerebro/${s}?${q}&calidad=3`);
    assert.equal(r.estado, 200, `cerebro ${s} responde 200 (${r.estado})`);
    const bytes = Buffer.byteLength(r.texto, 'utf8');
    let json = null;
    try { json = JSON.parse(r.texto); } catch { /* se informa abajo */ }
    assert.ok(json && typeof json === 'object', `cerebro ${s} devuelve JSON`);
    const claves = [], cadenas = [];
    recorrer(json, claves, cadenas);
    for (const k of claves) assert.ok(!clavesProhibidas.has(k.toLowerCase()), `cerebro ${s} no debe exponer la clave «${k}»`);
    for (const texto of cadenas) {
      const bajo = texto.toLowerCase();
      for (const rb of rutasBoveda) assert.ok(!bajo.includes(rb), `cerebro ${s} no debe exponer la ruta temporal de la bóveda`);
      assert.ok(!texto.includes(LLAVE), `cerebro ${s} no debe exponer la llave nvapi completa`);
    }
    assert.ok(!r.texto.includes(LLAVE), `cerebro ${s} no debe exponer la llave nvapi completa (texto)`);
    console.log(`   cerebro/${s}: ${bytes} bytes`);
  }
  const rutaGrande = 'carpeta/grande.md';
  const nr = await api('GET', `/api/movil/nota?sector=archivos&${q}&id=${encodeURIComponent(rutaGrande)}`);
  assert.equal(nr.estado, 200, `nota de ${rutaGrande} responde 200 (${nr.estado})`);
  const nota = JSON.parse(nr.texto);
  assert.equal(typeof nota.titulo, 'string');
  assert.equal(typeof nota.texto, 'string');
  assert.match(nota.titulo, /grande/i, 'devuelve la nota pedida');
  const bytesTexto = Buffer.byteLength(nota.texto, 'utf8');
  assert.ok(bytesTexto > 0, 'la nota trae texto');
  assert.ok(bytesTexto <= 65536, `el texto se recorta a 64 KB (${bytesTexto} bytes)`);
  const fuera = await api('GET', `/api/movil/nota?sector=archivos&${q}&id=${encodeURIComponent('../x.md')}`);
  assert.equal(fuera.estado, 404, `una ruta fuera de la bóveda da 404 (${fuera.estado})`);
  paso(`API sin fugas; nota: ${bytesTexto} bytes de 100 KB; «../x.md» → 404`);

  // FASE · apagar la lectura: /nota 403 y la ficha pierde #btn-leer; después se vuelve a encender
  const off = await api('PUT', '/api/movil/ajustes', {leer_notas: false});
  assert.ok(off.estado >= 200 && off.estado < 300, `ajustes responde (${off.estado})`);
  const n403 = await api('GET', `/api/movil/nota?sector=archivos&${q}&id=${encodeURIComponent(rutaGrande)}`);
  assert.equal(n403.estado, 403, `con la lectura apagada, /nota da 403 (${n403.estado})`);
  await pag.reload();
  await esperar(() => pag.$('#sectores button[data-s="archivos"]'), 30000);
  await esperar(() => pag.evaluate(() => !!window.__cerebros?.diag), 30000);
  await irSector('archivos');
  await abrirFicha('grande');
  assert.equal(await pag.locator('#btn-leer').isVisible().catch(() => false), false, 'sin lectura, la ficha no muestra #btn-leer');
  paso('lectura apagada: /nota 403 y la ficha no ofrece «Leer»');
  await cerrarHoja();

  const on = await api('PUT', '/api/movil/ajustes', {leer_notas: true});
  assert.ok(on.estado >= 200 && on.estado < 300, `ajustes de vuelta responde (${on.estado})`);
  await pag.reload();
  await esperar(() => pag.$('#sectores button[data-s="archivos"]'), 30000);
  await esperar(() => pag.evaluate(() => !!window.__cerebros?.diag), 30000);
  await irSector('archivos');
  await abrirFicha('grande');
  assert.equal(await pag.locator('#btn-leer').isVisible().catch(() => false), true, 'la lectura vuelve con su botón');
  paso('lectura encendida de nuevo');

  // En el PC: Configuración › App móvil trae la casilla marcada, y desmarcarla apaga la lectura.
  const pc = await (await nav.newContext({viewport: {width: 1500, height: 900}})).newPage();
  pc.on('pageerror', e => errores.push(e.message));
  await pc.goto(URL);
  await pc.waitForFunction(() => window.__lince?.abrirConfiguracion, null, {timeout: 40000});
  await pc.evaluate(() => window.__lince.abrirConfiguracion('movil'));
  const casilla = pc.getByLabel(/Permitir leer notas desde el teléfono/);
  await casilla.waitFor({timeout: 30000});
  assert.equal(await casilla.isChecked(), true, 'viene marcada');
  await casilla.uncheck();
  await esperar(async () => (await api('GET', `/api/movil/nota?sector=archivos&${q}&id=${encodeURIComponent(rutaGrande)}`)).estado === 403, 20000);
  paso('PC: la casilla viene marcada y al desmarcarla /nota da 403');

  assert.deepEqual(errores, [], 'errores de página: ' + errores.join(' | '));
  console.log('\nE2E v21 OK');
  await fin(0);
} catch (e) {
  console.error('FALLÓ:', e.message);
  await fin(1);
}
