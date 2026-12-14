// E2E v23: sistemas hijos de punta a punta con CLIs FALSAS (no gasta cuota). Un Lince aislado: el Director principal propone,
// se lanza, el director hijo arma su equipo y ordena, entrega, se rechaza y se revierte; además: lo escrito fuera de la carpeta
// del contrato vuelve atrás, un hijo no usa agentes del principal ni crea sistemas, y «apagar» mata también a los nietos.
//
//   node tests/e2e/sistemas.mjs     Variables: LINCE_EXE (por defecto target/debug/lince.exe)
import {spawn, execFileSync} from 'node:child_process';
import {existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'debug', 'lince.exe');
assert.ok(existsSync(exe), `falta ${exe}: corre cargo build`);
const core = process.env.PLAYWRIGHT_CORE ?? [
  join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'),
  join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core'),
].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
assert.ok(core && navegador, 'faltan playwright-core o el navegador');
const {chromium} = createRequire(import.meta.url)(core);
let nav;
const PUERTO = 7993, URL_ = `http://127.0.0.1:${PUERTO}`;
const dormir = ms => new Promise(r => setTimeout(r, ms));
const tmp = mkdtempSync(join(tmpdir(), 'lince-sis-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto'), marca = join(tmp, 'nieto.txt');
const temporales = join(tmp, 'temp');
for (const d of [orq, join(proyecto, 'sub'), join(tmp, 'local'), join(temporales, 'lince-wt')]) mkdirSync(d, {recursive: true});
// Un archivo donde iría su copia aparte: ese sistema no puede crearla y trabaja sobre la carpeta (el camino de reserva).
const sinCopia = id => writeFileSync(join(temporales, 'lince-wt', id), 'ocupado');
writeFileSync(join(proyecto, 'sub', 'base.txt'), 'base\n');
writeFileSync(join(proyecto, 'raiz.txt'), 'raiz\n');
const llaveProyecto = 'sk-ant-api03-' + 'Qq7'.repeat(30);
writeFileSync(join(proyecto, 'CLAUDE.md'), `@AGENTS.md\nREGLA-DEL-PROYECTO: sin emojis. Clave de ejemplo ${llaveProyecto}\n`);
const git = (...a) => execFileSync('git', ['-C', proyecto, '-c', 'user.name=t', '-c', 'user.email=t@local', ...a]);
git('init', '-q'); git('add', '-A'); git('commit', '-qm', 'base');

const falso = join(tmp, 'falso.mjs');
writeFileSync(falso, `
import {readFileSync, writeFileSync, appendFileSync} from 'node:fs';
import {spawn} from 'node:child_process';
const [rol] = process.argv.slice(2);
const todo = readFileSync(0, 'utf8');
appendFileSync(${JSON.stringify(join(tmp, 'recibido.log'))}, '\\n=== ' + rol + ' ===\\n' + todo);
const msg = todo.split('MENSAJE PARA EL DIRECTOR:').pop();
if (rol !== 'sub' && todo.includes('Eres el director del sistema') && todo.includes('VIDEOS-BETA')) {
  console.log(msg.includes('Empieza tu misión') ? '<equipo>[{"nombre":"guionista","modelo":"falso-sub"},{"nombre":"editor","modelo":"falso-sub"},{"nombre":"musico","modelo":"falso-sub"}]</equipo><orden para="guionista">SOLOLEE</orden>' : 'Equipo listo.');
  process.exit(0);
}
if (rol === 'sub') {
  if (todo.includes('ABSOLUTA')) {
    writeFileSync(${JSON.stringify(join(proyecto, 'raiz.txt'))}, 'pisado por ruta absoluta\\n');
    console.log('escribi fuera de mi copia');
  } else if (todo.includes('SOLOLEE')) {
    console.log('leido ' + Date.now());
  } else if (todo.includes('LENTO')) {
    spawn(process.execPath, ['-e', ${JSON.stringify(`setTimeout(() => require('fs').writeFileSync(${JSON.stringify(marca)}, 'vivo'), 6000)`)}], {stdio: 'ignore'});
    setTimeout(() => console.log('tarde'), 60000);
  } else {
    writeFileSync('hecho.txt', 'hecho\\n');
    writeFileSync('../fuera.txt', 'no debo estar\\n');
    writeFileSync('../raiz.txt', 'pisado\\n');
    console.log('creé hecho.txt');
  }
} else if (todo.includes('Eres el director del sistema')) {
  const lento = msg.includes('LENTO');
  if (msg.includes('DOS-A-LA-VEZ') && msg.includes('Empieza tu misión')) console.log('<orden para="obrero">crea hecho.txt</orden><orden para="lector">SOLOLEE</orden>');
  else if (msg.includes('ABSOLUTA') && msg.includes('Empieza tu misión')) console.log('<orden para="obrero">ABSOLUTA</orden>');
  else if (msg.includes('Empieza tu misión')) console.log('<equipo>[{"nombre":"Obrero","rol":"hace","modelo":"falso-sub","escribe":true}]</equipo>'
    + '<orden para="Obrero">' + (lento ? 'LENTO' : 'crea hecho.txt') + '</orden><orden para="implementador">no debería poder</orden>'
    + '<sistema>{"nombre":"Nieto","objetivo":"no debe existir"}</sistema><recordar>no debe guardarse</recordar>');
  else console.log('Misión cumplida: creé hecho.txt y lo verifiqué.');
} else if (msg.includes('agente-beta que haga videos')) {
  console.log('Lo propongo.<sistema>{"nombre":"agente-beta","objetivo":"VIDEOS-BETA: hacer videos","rol":"dirige la producción"}</sistema>');
} else if (msg.includes('encarga')) {
  const lento = msg.includes('LENTO');
  console.log('Propongo el sistema.<sistema>{"nombre":"' + (lento ? 'Lento' : 'Prueba') + '","objetivo":"' + (lento ? 'LENTO' : 'crear hecho.txt') + '","carpeta":"sub","escribe":true,"permanente":' + lento + '}</sistema>');
} else console.log(msg.includes('<reporte_de_sistema') ? 'recibí el reporte' : 'ok');
`);

const modelo = (id, rol, costo, dirige) => `[[modelos]]
id = "${id}"
nombre = "${id}"
comando = [${JSON.stringify(process.execPath)}, ${JSON.stringify(falso)}, "${rol}"]
formato = "texto"
entrada = "stdin"
costo = "${costo}"
puede_editar = true
puede_dirigir = ${dirige}
timeout_s = 120
`;
writeFileSync(join(orq, 'lince.toml'), `[servidor]
puerto = ${PUERTO}
[proyecto]
carpeta = ${JSON.stringify(proyecto)}
${modelo('falso-dir', 'dir', 'pago', true)}
${modelo('falso-sub', 'sub', 'gratis', false)}
[director]
id = "director"
nombre = "Director"
modelo_id = "falso-dir"
[[agentes]]
id = "implementador"
nombre = "Implementador"
modelo_id = "falso-sub"
rol = "escribe"
solo_lectura = false
`);

const srv = spawn(exe, ['--sin-ventana'], {cwd: orq, env: {...process.env, LOCALAPPDATA: join(tmp, 'local'), TEMP: temporales, TMP: temporales}, stdio: 'ignore'});
const salir = () => { try { srv.kill(); } catch { /* ya salió */ } };
process.on('exit', salir);
const api = async (m, ruta, cuerpo) => {
  const r = await fetch(URL_ + ruta, {method: m, headers: {'content-type': 'application/json'}, body: cuerpo ? JSON.stringify(cuerpo) : undefined});
  const texto = await r.text();
  return {estado: r.status, texto, json: () => JSON.parse(texto)};
};
const sistemas = async () => (await api('GET', '/api/sistemas')).json().sistemas;
// Holgado: cada orden que escribe saca varias fotos de git, y con la máquina cargada eso pesa.
async function hasta(que, cond, ms = 150000) {
  for (const t0 = Date.now(); Date.now() - t0 < ms; await dormir(250)) { const v = await cond(); if (v) return v; }
  throw new Error('no llegó: ' + que);
}
const fase = (nombre, f) => hasta(`${nombre} en ${f}`, async () => (await sistemas()).find(s => s.nombre === nombre && s.fase === f))
  .catch(async e => { const x = (await sistemas()).find(s => s.nombre === nombre); console.log('#', x?.fase, x?.motivo, x?.turnos, x?.activo_ms, JSON.stringify(x?.bitacora)); throw e; });
const pedir = async (sesion, texto) => {
  assert.equal((await api('POST', `/api/sesiones/${sesion}/mensaje`, {texto})).estado, 202);
  await hasta('turno libre', async () => (await api('GET', '/api/sesiones')).json().find(s => s.id === sesion && !s.ocupado));
};

try {
  await hasta('servidor', async () => { try { return (await fetch(URL_ + '/api/agentes')).ok; } catch { return false; } });
  const sesion = (await api('GET', '/api/sesiones')).json()[0].id;

  await pedir(sesion, 'encarga hecho.txt a un sistema');
  const s = await fase('Prueba', 'propuesto');
  assert.ok(s.escribe && s.contrato.carpeta.endsWith('sub'), 'propuesto con escritura en sub/');
  assert.ok(!existsSync(join(proyecto, 'sub', 'hecho.txt')), 'proponer no ejecuta nada');

  sinCopia(s.id);
  const dos = await Promise.all([1, 2].map(() => api('POST', `/api/sistemas/${s.id}/lanzar`)));
  assert.deepEqual(dos.map(r => r.estado).sort(), [200, 400], 'un doble «Lanzar» arranca una sola vez');
  const e = await fase('Prueba', 'espera');
  assert.equal(readFileSync(join(proyecto, 'sub', 'hecho.txt'), 'utf8'), 'hecho\n');
  // Desde v27.1 lo escrito fuera de la carpeta del contrato no se revierte: se avisa, con la forma de recuperarlo.
  assert.ok(e.bitacora.some(b => /^aviso:/.test(b) && b.includes('fuera.txt') && b.includes('raiz.txt')), 'lo escrito fuera de la carpeta se avisa');
  assert.deepEqual(e.equipo.map(x => x.id), ['obrero']);
  assert.ok(e.entrega.resumen.includes('cumplida') && e.entrega.archivos.some(a => a.endsWith('hecho.txt')), 'entrega con archivos');
  assert.equal(e.entrega.evidencia, '', 'sin tests: sin evidencia');
  assert.equal((await sistemas()).length, 1, 'un hijo no crea sistemas');
  const recibido = readFileSync(join(tmp, 'recibido.log'), 'utf8');
  assert.ok(recibido.includes('agente desconocido'), 'el hijo no alcanza a los agentes del principal');
  assert.ok(recibido.split('=== sub ===')[1].includes('contrato_de_mision'), 'el subagente recibe el contrato');
  assert.ok(!existsSync(join(proyecto, 'sub', '.lince', 'proyecto.md')) || !readFileSync(join(proyecto, 'sub', '.lince', 'proyecto.md'), 'utf8').includes('no debe guardarse'), 'el hijo no escribe memoria');
  assert.equal((await api('GET', '/api/sesiones')).json().length, 1, 'la sesión del hijo no es una pestaña');

  const neto = (await api('GET', `/api/sistemas/${s.id}/diff`)).json().archivos;
  assert.deepEqual(neto.map(a => [a.ruta, a.estado]), [['hecho.txt', 'A']], 'diff neto por archivo');
  assert.ok(neto[0].diff.includes('+hecho'));
  await pedir(sesion, '¿novedades?');
  assert.ok(readFileSync(join(tmp, 'recibido.log'), 'utf8').includes('<reporte_de_sistema'), 'el principal recibe el reporte');

  // Tocas el archivo DESPUÉS del sistema: el plan lo avisa y la copia permite recuperar tu cambio.
  writeFileSync(join(proyecto, 'sub', 'hecho.txt'), 'mi cambio posterior\n');
  const plan = (await api('GET', `/api/sistemas/${s.id}/plan-revertir`)).json();
  assert.deepEqual([plan.archivos, plan.posteriores], [['hecho.txt'], ['hecho.txt']], 'avisa de lo cambiado después');
  assert.equal(readFileSync(join(proyecto, 'sub', 'hecho.txt'), 'utf8'), 'mi cambio posterior\n', 'el plan no toca nada');
  const rech = (await api('POST', `/api/sistemas/${s.id}/rechazar`, {revertir: true})).json();
  const copia = rech.avisos.join(' ').match(/refs\/lince\/revertido\/[\w-]+\/\d+/)?.[0];
  assert.ok(copia, 'dice dónde quedó la copia');
  assert.equal(String(execFileSync('git', ['-C', proyecto, 'show', `${copia}:sub/hecho.txt`])).trim(), 'mi cambio posterior');
  assert.ok(!existsSync(join(proyecto, 'sub', 'hecho.txt')), 'rechazar y revertir deshace lo del sistema');
  assert.equal((await sistemas())[0].fase, 'archivado', 'efímero: se archiva solo');

  await pedir(sesion, 'encarga algo LENTO');
  const l = await fase('Lento', 'propuesto');
  assert.equal((await api('POST', `/api/sistemas/${l.id}/lanzar`)).estado, 200);
  await hasta('el subagente lento arrancó', () => readFileSync(join(tmp, 'recibido.log'), 'utf8').split('=== sub ===').slice(1).some(x => x.includes('LENTO')));
  await dormir(1000);
  assert.equal((await api('POST', '/api/sistemas/apagar')).json().apagados, 1);
  await fase('Lento', 'apagado');
  await dormir(7000);
  assert.ok(!existsSync(marca), 'apagar mata también a los nietos');
  assert.equal((await api('DELETE', `/api/sistemas/${l.id}`)).estado, 200);
  assert.equal((await sistemas()).length, 1);

  // Presupuesto: con 1 ronda alcanza a ordenar, pero no a ver el resultado: queda en pausa. De paso, la creación desde el panel.
  const c = await api('POST', '/api/sistemas', {sesion, propuesta: {nombre: 'Corto', objetivo: 'crear hecho.txt', carpeta: 'sub', presupuesto: {turnos: 1}}});
  assert.equal(c.estado, 200, c.texto);
  assert.equal((await api('POST', `/api/sistemas/${c.json().id}/lanzar`)).estado, 200);
  const corto = await fase('Corto', 'pausado');
  assert.match(corto.motivo, /rondas/);
  assert.deepEqual([corto.turnos, corto.ordenes_sub.obrero], [1, 1], 'la orden de la única ronda sí se ejecuta, y se cuenta aparte');
  assert.ok(corto.bitacora.some(l => l.startsWith('→ obrero:')), 'bitácora del sistema');
  const promptHijo = readFileSync(join(tmp, 'recibido.log'), 'utf8');
  assert.ok(promptHijo.includes('REGLA-DEL-PROYECTO') && !promptHijo.includes(llaveProyecto), 'el director hijo recibe las reglas del proyecto, sin secretos');

  // Ampliar un sistema detenido por tope y reanudarlo con una nota.
  assert.equal((await api('POST', `/api/sistemas/${c.json().id}/ampliar`)).estado, 200);
  const amplio = (await sistemas()).find(s => s.nombre === 'Corto');
  assert.deepEqual([amplio.presupuesto.turnos, amplio.presupuesto.minutos, amplio.ordenes_sub], [16, 60, {}]);
  assert.equal((await api('POST', `/api/sistemas/${c.json().id}/reanudar`, {nota: 'NOTA-DE-RUMBO'})).estado, 200);
  await fase('Corto', 'espera');
  assert.ok(readFileSync(join(tmp, 'recibido.log'), 'utf8').includes('NOTA-DE-RUMBO'), 'la nota llega al director hijo');

  // Carpeta ocupada: no se degrada en silencio. Se pregunta, y se puede esperar (con el equipo elegido por ti).
  const crear = async propuesta => (await api('POST', '/api/sistemas', {sesion, propuesta: {carpeta: 'sub', escribe: true, permanente: true, ...propuesta}})).json().id;
  const primero = await crear({nombre: 'Ocupa', objetivo: 'LENTO', equipo: [{nombre: 'Obrero', modelo: 'falso-sub', escribe: true}]});
  const detras = await crear({nombre: 'Detras', objetivo: 'crear hecho.txt'});
  sinCopia(primero); sinCopia(detras);
  assert.equal((await api('POST', `/api/sistemas/${primero}/lanzar`)).estado, 200);
  const pregunta = await api('POST', `/api/sistemas/${detras}/lanzar`);
  assert.deepEqual([pregunta.estado, pregunta.json().puede_esperar], [409, true], pregunta.texto);
  assert.equal((await sistemas()).find(s => s.id === detras).fase, 'propuesto', 'preguntar no lanza');
  assert.equal((await api('POST', `/api/sistemas/${detras}/lanzar`, {esperar: true})).estado, 200);
  assert.ok((await sistemas()).find(s => s.id === detras).en_cola);
  await dormir(3000);
  assert.equal((await sistemas()).find(s => s.id === detras).fase, 'propuesto', 'sigue en cola mientras el otro escribe');
  assert.equal((await api('POST', `/api/sistemas/${primero}/apagar`)).estado, 200);
  await fase('Detras', 'espera');
  assert.ok(existsSync(join(proyecto, 'sub', 'hecho.txt')), 'al liberarse la carpeta, escribió');
  assert.equal((await api('POST', `/api/sistemas/${detras}/rechazar`, {revertir: true})).estado, 200);
  for (const id of [primero, detras]) assert.equal((await api('DELETE', `/api/sistemas/${id}`)).estado, 200);
  // Un subagente que escribe y otro que solo lee (verificado) en la MISMA respuesta: no pueden esperarse entre sí.
  for (let i = 0; i < 4; i++) {
    const id = await crear({nombre: `Dos ${i}`, objetivo: 'DOS-A-LA-VEZ', equipo: [{nombre: 'Obrero', modelo: 'falso-sub', escribe: true}, {nombre: 'Lector', modelo: 'falso-sub'}]});
    assert.equal((await api('POST', `/api/sistemas/${id}/lanzar`)).estado, 200);
    await fase(`Dos ${i}`, 'espera');
    assert.equal((await api('POST', `/api/sistemas/${id}/rechazar`, {revertir: true})).estado, 200);
    assert.equal((await api('DELETE', `/api/sistemas/${id}`)).estado, 200);
  }
  // En copia aparte (lo normal): dos escriben a la vez en la misma carpeta, nada llega a la tuya hasta aprobar, aprobar
  // integra, y si cambiaste lo mismo hay conflicto y no se toca nada.
  rmSync(join(proyecto, 'fuera.txt'), {force: true}); git('checkout', '--', 'raiz.txt'); // restos del caso en la propia carpeta (desde v27.1 se avisan, no se revierten)
  const hecho = join(proyecto, 'sub', 'hecho.txt');
  const uno = await crear({nombre: 'Copia', objetivo: 'crear hecho.txt'}), par = await crear({nombre: 'Paralelo', objetivo: 'crear hecho.txt'});
  for (const id of [uno, par]) assert.equal((await api('POST', `/api/sistemas/${id}/lanzar`)).estado, 200, 'sin preguntar: cada uno en su copia');
  const enCopia = await fase('Copia', 'espera');
  await fase('Paralelo', 'espera');
  assert.ok(!existsSync(hecho) && !existsSync(join(proyecto, 'fuera.txt')), 'tu carpeta no cambia mientras no apruebes');
  assert.ok(enCopia.worktree && existsSync(join(enCopia.worktree, 'sub', 'hecho.txt')), 'lo suyo está en su copia');
  assert.deepEqual((await api('GET', `/api/sistemas/${uno}/diff`)).json().archivos.map(a => a.ruta), ['hecho.txt']);
  const si = await api('POST', `/api/sistemas/${uno}/aprobar`);
  assert.equal(si.estado, 200, si.texto);
  assert.equal(readFileSync(hecho, 'utf8').trim(), 'hecho', 'aprobar lo integra');
  assert.equal(readFileSync(join(proyecto, 'raiz.txt'), 'utf8').trim(), 'raiz');
  assert.ok(!existsSync(enCopia.worktree), 'la copia se quita');
  writeFileSync(hecho, 'mio\n');
  const no = await api('POST', `/api/sistemas/${par}/aprobar`);
  assert.equal(no.estado, 400, 'conflicto');
  assert.match(no.texto, /conflicto/);
  assert.equal((await sistemas()).find(x => x.id === par).fase, 'espera');
  assert.equal(readFileSync(hecho, 'utf8'), 'mio\n', 'el conflicto no toca lo tuyo');
  assert.equal((await api('POST', `/api/sistemas/${par}/rechazar`)).estado, 200);
  assert.equal(readFileSync(hecho, 'utf8'), 'mio\n');
  rmSync(hecho);
  for (const id of [uno, par]) assert.equal((await api('DELETE', `/api/sistemas/${id}`)).estado, 200);
  // Un agente que escribe en TU carpeta con una ruta absoluta: no se revierte, pero se avisa en tu chat y queda cómo estaba.
  const absoluto = await crear({nombre: 'Absoluto', objetivo: 'ABSOLUTA', equipo: [{nombre: 'Obrero', modelo: 'falso-sub', escribe: true}]});
  assert.equal((await api('POST', `/api/sistemas/${absoluto}/lanzar`)).estado, 200);
  await fase('Absoluto', 'espera');
  const corte = new AbortController();
  setTimeout(() => corte.abort(), 2000);
  let flujo = '';
  try { for await (const trozo of (await fetch(`${URL_}/api/eventos?sesiones=${sesion}`, {signal: corte.signal})).body) flujo += Buffer.from(trozo).toString('utf8'); } catch { /* cortado a propósito */ }
  const ref = flujo.match(/carpeta real: raiz\.txt.*?(refs\/lince\/revertido\/[\w-]+\/\d+-antes)/)?.[1];
  assert.ok(ref, 'aviso en el chat de la pestaña con la copia');
  assert.equal(String(execFileSync('git', ['-C', proyecto, 'show', `${ref}:raiz.txt`])).trim(), 'raiz');
  git('checkout', '--', 'raiz.txt');
  assert.equal((await api('DELETE', `/api/sistemas/${absoluto}`)).estado, 200);
  await hasta('refs del sistema borradas', () => !String(execFileSync('git', ['-C', proyecto, 'for-each-ref', `refs/lince/checkpoints/s${absoluto}/`, `refs/lince/sistemas/s${absoluto}/`])).trim());
  const mal = await api('POST', '/api/sistemas', {sesion, propuesta: {nombre: 'X', objetivo: 'y', comando: ['cmd']}});
  assert.equal(mal.estado, 400, 'una propuesta con comando se rechaza');
  console.log('ok · backend');

  // La pestaña AGENTES: proponer, lanzar, revisar la entrega y aprobar, todo con el ratón.
  git('add', '-A'); git('commit', '--allow-empty', '-qm', 'antes del panel');
  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const pag = await (await nav.newContext({viewport: {width: 1400, height: 900}})).newPage();
  await pag.addInitScript(() => localStorage.setItem('lince.sistemas-abiertos', '{"*":true}')); // v29: tarjetas de Sistemas desplegadas
  const errores = [];
  pag.on('pageerror', e => errores.push(e.message));
  await pag.goto(URL_);
  await pag.keyboard.press('Escape'); // el asistente de primer uso, si sale
  await pag.click('button.d-tab[aria-label="Sistemas"]');
  await pag.waitForSelector('.ag-sis >> text=Corto');
  await pag.click('#agentes button:has-text("Nuevo")');
  await pag.fill('#ag-f-nombre', 'Desde el panel');
  // Una llave falsa en el objetivo: ni el director hijo ni su subagente deben recibirla.
  const llave = 'sk-ant-api03-' + 'Zz9'.repeat(30);
  await pag.fill('#ag-f-objetivo', 'crear hecho.txt con la clave ' + llave);
  await pag.fill('#ag-f-carpeta', 'sub');
  await pag.check('.ag-marca input >> nth=0');
  await pag.click('.modal button:has-text("Proponer")');
  const mia = pag.locator('.ag-sis', {hasText: 'Desde el panel'});
  await mia.locator('button:has-text("Lanzar")').waitFor();
  await dormir(2000); // las lunas de los sistemas ya nacidos, en la escena
  // Cuántas Nave B se ven: sus piezas son grupos «part_*» (varios por nave, en la misma posición).
  const naves = () => pag.evaluate(() => {
    const vistas = new Set();
    window.__lince.M.escena.traverse(o => {
      if (!o.name.startsWith('part_')) return;
      for (let x = o; x; x = x.parent) if (!x.visible) return;
      vistas.add(o.parent.getWorldPosition(new window.__lince.M.camara.position.constructor()).toArray().map(Math.round).join());
    });
    return vistas.size;
  });
  const navesAntes = await naves();
  await mia.locator('button:has-text("Lanzar")').click();
  // La creación se anima EN la escena de Órbitas: el planeta sigue estéril hasta que llega la cápsula.
  await pag.waitForSelector('.lz-hud', {timeout: 20000});
  const nacidos = () => pag.evaluate(() => window.__lince.M.hijos.diagnostico().nacidos);
  const antesDeLlegar = await nacidos();
  const faseLz = () => pag.evaluate(() => window.__lince.M.lanzamiento?.fase() ?? null);
  for (let i = 0; i < 8 && await pag.$('.lz-hud'); i++) {
    const f = await faseLz();
    if (f === 'birth') break;
    await dormir(f === 'countdown' ? 1200 : 700);
    if (process.env.CAPTURA && ['countdown', 'liftoff', 'cruise'].includes(f)) await pag.screenshot({path: join(process.env.CAPTURA, `lz-${f}.png`)});
    assert.equal(await nacidos(), antesDeLlegar, 'estéril hasta que llega');
    await pag.click('.lz-hud button:has-text("Saltar fase")');
  }
  await hasta('nace al llegar', async () => await nacidos() === antesDeLlegar + 1, 20000);
  assert.equal(await faseLz(), 'birth');
  assert.equal(await naves(), navesAntes + 1, 'en el nacimiento se ve una sola Nave B');
  if (process.env.CAPTURA) { await dormir(2500); await pag.screenshot({path: join(process.env.CAPTURA, 'lz-birth.png')}); }
  if (await pag.$('.lz-hud')) await pag.click('.lz-hud button:has-text("Saltar todo")');
  await pag.waitForFunction(() => !window.__lince.M.lanzamiento && window.__lince.M.vista.tipo === 'hijo' && !window.__lince.M.viaje, null, {timeout: 30000});
  assert.equal(await pag.evaluate(() => window.__lince.M.camara.near), 1);
  assert.equal(await naves(), navesAntes + 1, 'al terminar, la nave queda como luna del sistema');
  await mia.locator('button:has-text("Revisar entrega")').click({timeout: 60000});
  await pag.waitForSelector('.modal .ag-diffs .ag-pre >> text=+hecho');
  await pag.waitForSelector('.modal .ag-aviso');
  if (process.env.CAPTURA) await pag.screenshot({path: join(process.env.CAPTURA, 'agentes-entrega.png')});
  const visto = readFileSync(join(tmp, 'recibido.log'), 'utf8');
  assert.ok(!visto.includes(llave) && visto.includes('[SECRETO-OCULTO]'), 'el escudo cubre la ruta del hijo');
  assert.ok(!existsSync(join(proyecto, 'sub', 'hecho.txt')), 'aún no está en tu carpeta');
  await pag.click('.modal button:has-text("Aprobar e integrar")');
  await pag.waitForSelector('.ag-archivo >> text=Archivados');
  await hasta('integrado en la carpeta', () => existsSync(join(proyecto, 'sub', 'hecho.txt')));
  if (process.env.CAPTURA) await pag.screenshot({path: join(process.env.CAPTURA, 'agentes.png')});
  // Clonar precarga el contrato; se puede elegir el modelo de cada subagente.
  await pag.locator('.ag-sis', {hasText: 'Corto'}).locator('button:has-text("Clonar")').click();
  assert.equal(await pag.inputValue('#ag-f-nombre'), 'Corto 2');
  assert.equal(await pag.inputValue('#ag-f-objetivo'), 'crear hecho.txt');
  await pag.click('.modal button:has-text("Añadir subagente")');
  await pag.fill('.ag-fila input[type=text]', 'Revisora');
  await pag.selectOption('.ag-fila select', 'falso-sub');
  await pag.click('.modal button:has-text("Proponer")');
  await pag.waitForSelector('.ag-sis:has-text("Corto 2") .ag-equipo:has-text("Revisora (falso-sub)")');
  console.log('ok · pestaña Agentes');

  // Una sola escena: la pestaña aleja la cámara, elegir un sistema viaja hasta él y Esc vuelve al principal.
  const vista = tipo => pag.waitForFunction(x => window.__lince.M.vista.tipo === x && !window.__lince.M.viaje && window.__lince.M.sector === 'orbes', tipo, {timeout: 20000});
  const diag = () => pag.evaluate(() => window.__lince.M.hijos.diagnostico());
  await pag.click('button.d-tab[aria-label="Sistemas"]');
  await vista('global');
  await pag.waitForFunction(() => window.__lince.M.hijos.diagnostico().sistemas >= 2);
  if (process.env.CAPTURA) { await dormir(1500); await pag.screenshot({path: join(process.env.CAPTURA, 'global.png')}); }
  await pag.click('.ag-nom:has-text("Corto")');
  await vista('hijo');
  if (process.env.CAPTURA) { await dormir(1500); await pag.screenshot({path: join(process.env.CAPTURA, 'hijo.png')}); }
  await pag.keyboard.press('Escape');
  await vista('principal');
  await pag.keyboard.press('Alt+6');
  await vista('global');
  await pag.keyboard.press('Alt+1');
  await vista('principal');
  await pag.click('.ag-nom:has-text("Corto")');
  await vista('hijo');
  await pag.click('.ag-nom[title="Pestaña visible: centrar su sistema"]');
  await vista('principal');
  assert.ok((await diag()).nacidos >= 1, 'el sistema lanzado está completo');
  assert.equal((await fetch(URL_ + '/universo3d.js')).status, 404);
  assert.deepEqual(errores, [], 'sin errores en la página');
  console.log('ok · una sola escena y viaje de cámara');

  // «Crea un agente director llamado agente-beta que haga videos»: propuesto, lanzado, y sus 3 subagentes en órbita.
  await pedir((await api('GET', '/api/sesiones')).json()[0].id, 'crea un agente director llamado agente-beta que haga videos, con sus propios agentes');
  await pag.click('button.d-tab[aria-label="Sistemas"]');
  await pag.locator('.ag-sis', {hasText: 'agente-beta'}).locator('button:has-text("Lanzar")').click();
  await pag.click('.lz-hud button:has-text("Saltar todo")', {timeout: 30000});
  await vista('hijo');
  const beta = (await sistemas()).find(s => s.nombre === 'agente-beta').id;
  await pag.waitForFunction(id => window.__lince.M.hijos.nodo(id)?.sol?.nodos.size === 3, beta, {timeout: 60000});
  assert.deepEqual(await pag.evaluate(id => [...window.__lince.M.hijos.nodo(id).sol.nodos.keys()], beta), ['guionista', 'editor', 'musico']);
  assert.deepEqual(errores, [], 'sin errores en la página');
  console.log('ok · agente-beta creado con 3 subagentes');
  console.log('E2E sistemas OK');
} catch (e) {
  console.error('FALLÓ:', e.message);
  try { console.error((await api('GET', '/api/sistemas')).texto.slice(0, 1500)); console.error(readFileSync(join(tmp, 'recibido.log'), 'utf8').slice(-1500)); } catch { /* sin datos */ }
  process.exitCode = 1;
} finally {
  await nav?.close();
  salir();
  await dormir(500);
  try { rmSync(tmp, {recursive: true, force: true}); } catch { /* aún abierto */ }
}
