// Mide los fps del mapa 3D con todos los orbes «trabajando» y órdenes en vuelo (plan v13: no bajar de 55 fps).
//
//   node tests/e2e/fps.mjs            Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, GPU=1 (ventana real, sin SwiftShader), SEG (3)
//
// Sin GPU el número lo pone SwiftShader (CPU): solo sirve para comparar antes/después, no contra los 55 fps.
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'release', 'lince.exe');
const core = process.env.PLAYWRIGHT_CORE ?? [
  join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'),
  join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core'),
].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
const {chromium} = createRequire(import.meta.url)(core);
const gpu = process.env.GPU === '1', seg = Number(process.env.SEG ?? 3);

const PUERTO = 7992, URL = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-fps-'));
mkdirSync(join(tmp, 'proyecto')); mkdirSync(join(tmp, 'local'));
const toml = readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(join(tmp, 'proyecto'))}`);
writeFileSync(join(tmp, 'lince.toml'), toml);
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});
const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let codigo = 1;
try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aún no escucha */ } await new Promise(r => setTimeout(r, 200)); }
  await fetch(`${URL}/api/config/apariencia`, {method: 'PUT', headers: {'content-type': 'application/json'},
    body: JSON.stringify({velocidad_orbitas: 1, auto_rotacion: true, densidad_estrellas: 1, mostrar_etiquetas: true, tamano_fuente: 100, movimiento: 'animado'})});
  const nav = await chromium.launch({executablePath: navegador, headless: !gpu, args: gpu ? [] : ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const ctx0 = await nav.newContext({viewport: {width: 1360, height: 860}}); await ctx0.addInitScript(() => localStorage.setItem('lince.sin-aviso-carpeta', 'true')); const pag = await ctx0.newPage();
  await pag.goto(URL);
  await pag.waitForFunction(() => window.__lince?.activa?.S.cargado && window.__lince.M.ok, null, {timeout: 20000});
  const r = await pag.evaluate(async seg => {
    const l = window.__lince, ids = [...l.M.nodos.keys()];
    ids.forEach(id => l.procesar(l.activa, {t: 'estado', n: 1, agente: id, estado: 'trabajando', ts: Date.now(), sesion: l.activa.id}));
    let cuadros = 0, parar = false, t0 = performance.now();
    const f = () => { cuadros++; if (!parar) requestAnimationFrame(f); }; requestAnimationFrame(f);
    let n = 9000;
    const orden = setInterval(() => ids.forEach(id => {
      l.procesar(l.activa, {t: 'orden', n: ++n, orden_id: n, de: 'director', para: id, texto: 'tarea de prueba', ts: Date.now(), sesion: l.activa.id});
      l.procesar(l.activa, {t: 'tocado', n: ++n, ruta: `a${n}.txt`, toque: {tipo: 'modificado', agente: id, ts: Date.now(), veces: 1, ck: null}, sesion: l.activa.id});
    }), 700);
    await new Promise(r => setTimeout(r, seg * 1000));
    parar = true; clearInterval(orden);
    return {orbes: ids.length, fps: +(cuadros / ((performance.now() - t0) / 1000)).toFixed(1)};
  }, seg);
  console.log(`${gpu ? 'GPU real' : 'SwiftShader (CPU)'} · ${r.orbes} orbes · ${r.fps} fps (${seg} s)`);
  await nav.close();
  codigo = 0;
} catch (e) { console.error('fps FALLÓ:', e.message ?? e); }
srv.kill(); await new Promise(r => setTimeout(r, 300));
try { rmSync(tmp, {recursive: true, force: true}); } catch { /* temporal */ }
process.exit(codigo);
