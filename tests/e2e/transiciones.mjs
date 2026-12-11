// Transiciones entre vistas: mide cada viaje cuadro a cuadro (saltos, pausas, giros bruscos y lo que se mueve después de llegar).
//   GPU=1 [CAPTURA=<carpeta>] node tests/e2e/transiciones.mjs
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {existsSync, mkdirSync, mkdtempSync, writeFileSync} from 'node:fs';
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
const {chromium} = createRequire(import.meta.url)(core);
const gpu = process.env.GPU === '1';
const dormir = ms => new Promise(r => setTimeout(r, ms));

const PUERTO = 7989, URL_ = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-transiciones-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto'), sis = join(orq, 'memoria', 'sistemas');
for (const d of [orq, proyecto, sis, join(tmp, 'local'), join(tmp, 'casa')]) mkdirSync(d, {recursive: true});
for (let i = 0; i < 30; i++) writeFileSync(join(proyecto, `nota-${i}.md`), `# Nota ${i}\n\n[[nota-${(i + 1) % 30}]]\n`);
writeFileSync(join(orq, 'lince.toml'), `[servidor]
puerto = ${PUERTO}
[proyecto]
carpeta = ${JSON.stringify(proyecto)}
[[modelos]]
id = "falso"
nombre = "Falso"
comando = ["node", "-e", "console.log('ok')"]
formato = "texto"
entrada = "stdin"
puede_dirigir = true
puede_editar = true
[director]
id = "director"
nombre = "Director"
modelo_id = "falso"
[[agentes]]
id = "a"
nombre = "Puesto a"
modelo_id = "falso"
rol = "x"
`);
writeFileSync(join(sis, 'x1700000000-0.json'), JSON.stringify({
  id: 'x1700000000-0', nombre: 'hijo', modelo: 'falso', contrato: {objetivo: 'prueba', carpeta: proyecto, fuera_de_alcance: '', criterio_exito: ''},
  escribe: false, permanente: true, fase: 'listo', creado: 1, origen: 's0', pos: [2500, -60, 1800],
  equipo: ['uno'].map(n => ({id: n, nombre: n, rol: 'x', modelo: 'falso', escribe: false, mcp: []})), equipo_fijo: true,
}));
const srv = spawn(exe, ['--sin-ventana'], {cwd: orq, env: {...process.env, USERPROFILE: join(tmp, 'casa'), LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
process.on('exit', () => { try { srv.kill(); } catch { /* ya salió */ } });
let nav, malos = 0;
try {
  for (const t0 = Date.now(); Date.now() - t0 < 30000;) { if (await fetch(URL_).then(r => r.ok, () => false)) break; await dormir(300); }
  nav = await chromium.launch({executablePath: navegador, headless: !gpu, args: gpu ? [] : ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const pag = await (await nav.newContext({viewport: {width: 1400, height: 900}})).newPage();
  const errores = [];
  pag.on('pageerror', e => errores.push(e.message));
  await pag.addInitScript(() => { localStorage.setItem('lince.sin-aviso-carpeta', 'true'); });
  await pag.goto(URL_);
  await pag.waitForFunction(() => window.__lince?.M.ok && window.__lince.M.hijos?.ids().length === 1, null, {timeout: 60000});
  await pag.keyboard.press('Escape');
  await dormir(1500);

  /** Lanza la transición y graba cada cuadro hasta 1,2 s después de llegar. */
  const medir = (accion) => pag.evaluate(async accion => {
    const {M} = window.__lince, cam = M.camara, ctl = M.controles;
    const hijo = M.hijos.ids()[0];
    const ir = {sector: s => M.irASector(s), sistema: id => M.verSistema(id === 'hijo' ? hijo : id)};
    const [tipo, dest] = accion.split(':');
    const f = [];
    const leer = () => {
      const p = cam.position, t = ctl.target, d = t.clone().sub(p).normalize();
      f.push({ms: performance.now(), p: [p.x, p.y, p.z], d: [d.x, d.y, d.z], fov: cam.fov, viajando: !!(M.vuelo || M.viaje)});
    };
    await new Promise(r => requestAnimationFrame(r));
    leer();
    ir[tipo](dest);
    let llego = null;
    await new Promise(r => { const paso = () => { leer(); const v = !!(M.vuelo || M.viaje || M.pendiente); if (!v && llego === null) llego = performance.now(); if ((llego !== null && performance.now() - llego > 1200) || f.length > 900) r(); else requestAnimationFrame(paso); }; requestAnimationFrame(paso); });
    return f;
  }, accion);

  const analizar = (nombre, f) => {
    const n = f.length, dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    const ang = (a, b) => Math.acos(Math.max(-1, Math.min(1, a[0] * b[0] + a[1] * b[1] + a[2] * b[2]))) * 180 / Math.PI;
    const total = dist(f[0].p, f[n - 1].p);
    const vel = [], giro = [];
    for (let i = 1; i < n; i++) { const dt = Math.max(1000 / 60, f[i].ms - f[i - 1].ms) / 1000; vel.push(dist(f[i].p, f[i - 1].p) / dt); giro.push(ang(f[i].d, f[i - 1].d) / dt); }
    const llegada = f.findIndex((x, i) => i > 0 && !x.viajando);
    const tramo = llegada > 0 ? llegada : n - 1;
    // Salto: un cuadro que mueve más de 3 veces que sus vecinos (con movimiento real).
    let saltos = 0, maxAcel = 0;
    for (let i = 1; i < vel.length - 1; i++) {
      const vecino = Math.max(vel[i - 1], vel[i + 1]);
      if (vel[i] > 200 && vel[i] > 3 * vecino) saltos++;
      const dtv = Math.abs(vel[i] - vel[i - 1]); maxAcel = Math.max(maxAcel, dtv);
    }
    // Giro brusco: velocidad angular de la mirada sobre 240°/s.
    const giroMax = Math.max(0, ...giro.slice(0, tramo)), iGiro = giro.indexOf(giroMax);
    // Pausa en medio del viaje: después de empezar a moverse, cuadros casi quietos antes de llegar.
    const vMax = Math.max(1, ...vel.slice(0, tramo));
    const ini = vel.findIndex(v => v > vMax * .15), fin = tramo - 1 - [...vel.slice(0, tramo)].reverse().findIndex(v => v > vMax * .15);
    let pausa = 0; for (let i = ini; i <= fin; i++) if (vel[i] < vMax * .03 && giro[i] < 5) pausa++;
    // Quieto mientras gira al inicio (sin traslación) y lo que se mueve tras llegar.
    const quietoInicio = vel.slice(0, tramo).findIndex(v => v > vMax * .05);
    const despues = llegada > 0 ? dist(f[llegada].p, f[n - 1].p) : 0;
    const giroDespues = llegada > 0 ? ang(f[llegada].d, f[n - 1].d) : 0;
    const dur = llegada > 0 ? (f[llegada].ms - f[0].ms) / 1000 : -1;
    const fovMax = Math.max(...f.map(x => x.fov)) - f[0].fov;
    const r = {nombre, dur: +dur.toFixed(2), recorrido: Math.round(total), saltos, giroMax: Math.round(giroMax), pausa, quietoInicio, despues: Math.round(despues), giroDespues: Math.round(giroDespues), fov: +fovMax.toFixed(1), enGiro: iGiro + '/' + tramo, dtGiro: Math.round(f[iGiro + 1].ms - f[iGiro].ms)};
    const problemas = [];
    if (saltos) problemas.push(`${saltos} salto(s)`);
    if (giroMax > 400) problemas.push(`giro brusco ${Math.round(giroMax)}°/s`);
    if (pausa > 3) problemas.push(`pausa de ${pausa} cuadros en medio`);
    if (despues > 150 || giroDespues > 10) problemas.push(`se mueve tras llegar (${Math.round(despues)} u, ${Math.round(giroDespues)}°)`);
    if (dur >= 0 && dur < .5 && total > 200) problemas.push('sin viaje visible');
    if (process.env.DEPURAR && problemas.length) console.log(JSON.stringify(f.slice(Math.max(0, iGiro - 3), iGiro + 3).map(x => ({ms: Math.round(x.ms - f[0].ms), p: x.p.map(Math.round), d: x.d.map(v => +v.toFixed(3)), v: x.viajando}))));
    if (problemas.length) malos++;
    console.log(`${problemas.length ? '✗' : '✓'} ${nombre.padEnd(26)} ${JSON.stringify(r)}${problemas.length ? '  → ' + problemas.join('; ') : ''}`);
    return r;
  };

  const RUTA = [
    ['órbitas → archivos', 'sector:archivos'], ['archivos → memoria', 'sector:memoria'], ['memoria → archivos', 'sector:archivos'],
    ['archivos → mcp', 'sector:mcp'], ['mcp → historial', 'sector:historial'], ['historial → archivos', 'sector:archivos'],
    ['archivos → órbitas', 'sector:orbes'], ['órbitas → mcp', 'sector:mcp'], ['mcp → órbitas', 'sector:orbes'],
    ['órbitas → historial', 'sector:historial'], ['historial → memoria', 'sector:memoria'], ['memoria → mcp', 'sector:mcp'],
    ['mcp → sistema hijo', 'sistema:hijo'], ['hijo → principal', 'sistema:principal'], ['principal → global', 'sistema:global'],
    ['global → hijo', 'sistema:hijo'], ['hijo → memoria', 'sector:memoria'], ['memoria → órbitas', 'sector:orbes'],
  ];
  for (const [nombre, accion] of RUTA) {
    const f = await medir(accion);
    analizar(nombre, f);
    if (process.env.CAPTURA) await pag.screenshot({path: join(process.env.CAPTURA, `trans-${nombre.replace(/[^a-z]+/gi, '-')}.png`)});
    await dormir(400);
  }
  assert.deepEqual(errores, [], 'sin errores en la página');
  console.log(malos ? `${malos} transición(es) con problemas` : 'TODO OK');
  if (malos && process.env.ESTRICTO) process.exitCode = 1;
} catch (e) {
  console.error('FALLÓ:', e.message); process.exitCode = 1;
} finally {
  await nav?.close();
  srv.kill();
}
