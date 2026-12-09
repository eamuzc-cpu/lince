// Capturas de pantalla de cada fase del plan v13 (.equipo/captura-v13-N.png), con la animaciÃ³n a mitad de camino.
//
//   node tests/e2e/capturas.mjs 1        (fase 1, 2 o 3)       Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, GPU=1
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const fase = process.argv[2] ?? '1';
const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'release', 'lince.exe');
const core = process.env.PLAYWRIGHT_CORE ?? [
  join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'),
  join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core'),
].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
const {chromium} = createRequire(import.meta.url)(core);
const gpu = process.env.GPU === '1';

const PUERTO = 7993, URL = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-cap-'));
mkdirSync(join(tmp, 'proyecto')); mkdirSync(join(tmp, 'local'));
const toml = readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(join(tmp, 'proyecto'))}`);
writeFileSync(join(tmp, 'lince.toml'), toml);
writeFileSync(join(tmp, 'proyecto', 'demo.txt'), 'hola\n');
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});
const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let codigo = 1;

/** Escenas por fase: `ev` dispara eventos como el servidor; cada una devuelve cuÃ¡nto esperar antes de la foto. */
const ESCENAS = {
  1: async (pag, ids) => {
    await pag.evaluate(([a, b, c]) => {
      const l = window.__lince, ev = e => l.procesar(l.activa, {...e, ts: Date.now(), sesion: l.activa.id});
      l.mostrarModulo('arch');
      for (const id of [a, b, c]) ev({t: 'estado', n: 1, agente: id, estado: 'trabajando'});
      ev({t: 'orden', n: 2, orden_id: 1, de: 'director', para: a, texto: 'haz una calculadora'});
      ev({t: 'orden', n: 3, orden_id: 2, de: 'director', para: b, texto: 'revisa los tests'});
      ev({t: 'orden', n: 4, orden_id: 3, de: 'director', para: c, texto: 'escribe el README'});
      ev({t: 'chat_delta', texto: 'Voy a repartir el trabajo: primero la calculadora, luego los tests y al final el README con'});
    }, ids);
    await pag.waitForTimeout(600);
    await pag.evaluate(([a, b]) => {
      const l = window.__lince, ev = e => l.procesar(l.activa, {...e, ts: Date.now(), sesion: l.activa.id});
      ev({t: 'resultado', n: 5, orden_id: 1, de: a, ok: true, resumen: 'listo', texto: 'listo'});
      ev({t: 'resultado', n: 6, orden_id: 2, de: b, ok: false, resumen: 'fallÃ³', texto: 'fallÃ³'});
      ev({t: 'tocado', n: 7, ruta: 'demo.txt', toque: {tipo: 'modificado', agente: a, ts: Date.now(), veces: 1, ck: null}});
    }, ids);
    return 330;
  },
  // 2: orbe que ondula (razonando), onda con el nombre del archivo y la tarjeta volando del orbe al chat
  2: async (pag, ids) => {
    await pag.evaluate(([a, b]) => {
      const l = window.__lince, ev = e => l.procesar(l.activa, {...e, ts: Date.now(), sesion: l.activa.id});
      l.mostrarModulo('chat'); l.M.enfocar(a);
      ev({t: 'estado', n: 1, agente: a, estado: 'trabajando'});
      ev({t: 'estado', n: 2, agente: b, estado: 'trabajando'});
    }, ids);
    await pag.waitForTimeout(1600);
    await pag.evaluate(([a, b]) => {
      const l = window.__lince, ev = e => l.procesar(l.activa, {...e, ts: Date.now(), sesion: l.activa.id});
      ev({t: 'tocado', n: 3, ruta: 'src/calculadora.js', accion: 'modificado', toque: {tipo: 'modificado', agente: a, ts: Date.now(), veces: 1, ck: null}});
      ev({t: 'orden', n: 4, orden_id: 1, de: 'director', para: b, texto: 'revisa la calculadora y escribe los tests'});
    }, ids);
    // sin GPU el navegador va a pocos cuadros: se congela el vuelo a media animaciÃ³n para que la foto lo muestre
    await pag.evaluate(() => { for (const a of document.querySelector('.ll-vuelo')?.getAnimations() ?? []) { a.pause(); a.currentTime = 170; } });
    if (process.env.DEPURAR) console.log(await pag.evaluate(() => { const g = document.querySelector('.ll-vuelo'); const c = g && getComputedStyle(g); return JSON.stringify({g: !!g, r: g?.getBoundingClientRect(), op: c?.opacity, vis: c?.visibility, disp: c?.display, tr: c?.transform, z: c?.zIndex, pos: c?.position, nanim: document.getAnimations().length, punto: document.elementFromPoint(1100, 130)?.className, pad: g?.parentElement?.tagName, ocultaPor: getComputedStyle(document.body).overflow + '/' + getComputedStyle(document.documentElement).zoom}); }));
    return 500;
  },
  // 3: tests verde/rojo con confeti, odómetro del gasto, «foto» del checkpoint, halo adelgazado y un agente que nace
  3: async (pag, ids) => {
    await pag.evaluate(([a, b, c]) => {
      const l = window.__lince, ev = e => l.procesar(l.activa, {...e, ts: Date.now(), sesion: l.activa.id});
      l.mostrarModulo('chat'); l.mostrarModulo('camb');
      const gasto = usd => ({t: 'gasto', n: 1, gasto: {usd, tokens_in: 12000, tokens_out: 3400, estimado: false, nivel: 'ok', fraccion: 0, limite: {usd: 0, tokens: 0}}});
      ev(gasto(0.0123));
      l.recibirSaldos({lista: [{proveedor: l.cfg.porId.get(a).proveedor, cuenta_id: 't', nombre: 'Principal', estado: 'ok', motivo: null, actualizado: Date.now() / 1000, disponible: true, saldo_monetario: null,
        ventanas: [{id: '5h', etiqueta: '5 h', usado: 0.85, nivel: 'berm', reinicia: 0, reinicia_texto: null}]}], sin_cuota: {}});
      ev({t: 'tests', n: 2, run: 1, comando: 'cargo test', pide: 'usuario'});
      ev({t: 'tests_avance', n: 3, run: 1, hechos: 14, total: 20, fallan: 3, linea: 'test cuenta::redondea ... FAILED'});
      ev({t: 'tests', n: 4, run: 2, comando: 'node --test', pide: 'director'});
      ev({t: 'tests_avance', n: 5, run: 2, hechos: 12, total: 12, fallan: 0, linea: 'test x ... ok'});
      ev({t: 'orden', n: 6, orden_id: 1, de: 'director', para: b, texto: 'edita la calculadora'});
      ev({t: 'tests_fin', n: 8, run: 2, ok: true, motivo: '', resumen: {pasan: 12, fallan: 0, total: 12, fallos: []}, ms: 1800});
      ev({t: 'resultado', n: 9, orden_id: 1, de: b, ok: true, escribe: true, resumen: 'listo', texto: 'listo', cambios: {n: 4, archivos: [{estado: 'M', ruta: 'calc.js', mas: 12, menos: 3}], mas: 12, menos: 3}});
      ev(gasto(0.0148));
      l.M.nacer(c);
    }, ids);
    await pag.waitForTimeout(500);
    await pag.evaluate(() => { for (const a of document.getAnimations()) if (a.effect?.target?.matches?.('.confeti, .ll-foto, .od-p')) { a.pause(); a.currentTime = 260; } });
    return 700;
  },
};

try {
  if (!ESCENAS[fase]) throw new Error(`no hay escena para la fase ${fase}`);
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aÃºn no escucha */ } await new Promise(r => setTimeout(r, 200)); }
  await fetch(`${URL}/api/config/apariencia`, {method: 'PUT', headers: {'content-type': 'application/json'},
    body: JSON.stringify({velocidad_orbitas: 1, auto_rotacion: true, densidad_estrellas: 1, mostrar_etiquetas: true, tamano_fuente: 100, movimiento: 'animado'})});
  const nav = await chromium.launch({executablePath: navegador, headless: !gpu, args: gpu ? [] : ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const ctx0 = await nav.newContext({viewport: {width: 1360, height: 860}}); await ctx0.addInitScript(() => localStorage.setItem('lince.sin-aviso-carpeta', 'true')); const pag = await ctx0.newPage();
  await pag.goto(URL);
  await pag.waitForFunction(() => window.__lince?.activa?.S.cargado && window.__lince.M.ok, null, {timeout: 20000});
  const ids = await pag.evaluate(() => [...window.__lince.M.nodos.keys()].slice(0, 3));
  const espera = await ESCENAS[fase](pag, ids);
  await pag.waitForTimeout(espera);
  const png = join(raiz, '.equipo', `captura-v13-${fase}.png`);
  await pag.screenshot({path: png});
  console.log('captura:', png);
  await nav.close();
  codigo = 0;
} catch (e) { console.error('capturas FALLÃ“:', e.message ?? e); }
srv.kill(); await new Promise(r => setTimeout(r, 300));
try { rmSync(tmp, {recursive: true, force: true}); } catch { /* temporal */ }
process.exit(codigo);

