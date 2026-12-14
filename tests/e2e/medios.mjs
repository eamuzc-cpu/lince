// E2E v26-8 con CLIs FALSAS (no gasta cuota ni GPU): importar un agente de medios desde su flujo real, chequeo previo,
// lanzar sobre una carpeta con miles de binarios sin colgarse, tarea con checkpoints de texto, métricas y lecciones.
//
//   node tests/e2e/medios.mjs     Variables: LINCE_EXE, CAPTURA (carpeta para la captura)
import {spawn, execFileSync} from 'node:child_process';
import {existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync} from 'node:fs';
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

const PUERTO = 7995, URL_ = `http://127.0.0.1:${PUERTO}`;
const dormir = ms => new Promise(r => setTimeout(r, ms));
const tmp = mkdtempSync(join(tmpdir(), 'lince-medios-'));
const orq = join(tmp, 'orq'), tienda = join(tmp, 'tienda'), medios = join(tienda, 'publicidad'), casa = join(tmp, 'casa'), temporales = join(tmp, 'temp');
const recibido = join(tmp, 'recibido.log');
for (const d of [orq, medios, join(casa, '.claude', 'agents'), join(tmp, 'local'), temporales]) mkdirSync(d, {recursive: true});
for (let i = 0; i < 4000; i++) writeFileSync(join(medios, `cuadro-${i}.png`), 'p');
writeFileSync(join(medios, 'GUIA.md'), '# Guía\nPuerta 3: revisa `revisor-falso`, que no produce.\n');
writeFileSync(join(tienda, 'README.md'), 'tienda\n');
const git = (...a) => execFileSync('git', ['-C', tienda, '-c', 'user.name=t', '-c', 'user.email=t@local', ...a]);
git('init', '-q'); git('add', 'README.md', 'publicidad/GUIA.md'); git('commit', '-qm', 'base');
const agente = (nombre, extra, cuerpo) => writeFileSync(join(casa, '.claude', 'agents', `${nombre}.md`), `---\nname: ${nombre}\ndescription: ${nombre} de videos\n${extra}---\n${cuerpo}\n`);
agente('director-falso', '', 'Produces videos. Tu manual es `publicidad\\GUIA.md`.');
agente('revisor-falso', 'tools: Read, Grep\n', 'Revisas y no produces.');

const falso = join(tmp, 'falso.mjs');
writeFileSync(falso, `
import {readFileSync, writeFileSync, appendFileSync} from 'node:fs';
const [rol] = process.argv.slice(2);
const todo = readFileSync(0, 'utf8');
appendFileSync(${JSON.stringify(recibido)}, '\\n=== ' + rol + ' ===\\n' + todo);
// El importado usa el modelo de su director también en los subagentes: se distinguen por el mensaje.
if (!todo.includes('MENSAJE PARA EL DIRECTOR:')) { writeFileSync('guion.md', 'guion de P05\\n'); writeFileSync('still.png', 'x'); console.log('guion escrito'); }
else if (todo.includes('Eres el director del sistema')) {
  const msg = todo.split('MENSAJE PARA EL DIRECTOR:').pop();
  console.log(msg.includes('<resultado') ? 'Puerta 1 lista: guion.md.' : '<orden para="director-falso-obrero">escribe el guion de P05</orden>');
} else {
  const msg = todo.split('MENSAJE PARA EL DIRECTOR:').pop();
  if (msg.includes('arma un sistema')) console.log('Importo el que ya tienes.<sistema>{"importar":"director-falso","carpeta":"publicidad"}</sistema>');
  else if (msg.includes('reescribe')) console.log(['primera', 'segunda'].map(n => '<editar_definicion sistema="director-falso" agente="director-falso-obrero" nota="' + n + '">Cuerpo ' + n + '</editar_definicion>').join('') + 'hecho');
  else if (msg.includes('anota')) console.log('<leccion sistema="director-falso">Cierra siempre con la marca LECCION-UNO</leccion>listo');
  else console.log(todo.includes('Agentes que el usuario YA tiene instalados') ? 'veo los instalados' : 'sin lista');
}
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
carpeta = ${JSON.stringify(tienda)}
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

const srv = spawn(exe, ['--sin-ventana'], {cwd: orq, env: {...process.env, USERPROFILE: casa, LOCALAPPDATA: join(tmp, 'local'), TEMP: temporales, TMP: temporales}, stdio: 'ignore'});
let nav;
process.on('exit', () => { try { srv.kill(); } catch { /* ya salió */ } });
const api = async (m, ruta, cuerpo) => {
  const r = await fetch(URL_ + ruta, {method: m, headers: {'content-type': 'application/json'}, body: cuerpo ? JSON.stringify(cuerpo) : undefined});
  const texto = await r.text();
  return {estado: r.status, texto, json: () => JSON.parse(texto)};
};
async function hasta(que, cond, ms = 150000) {
  for (const t0 = Date.now(); Date.now() - t0 < ms; await dormir(250)) { const v = await cond(); if (v) return v; }
  throw new Error('no llegó: ' + que);
}
const sistema = async () => (await api('GET', '/api/sistemas')).json().sistemas[0];
const pedir = async (sesion, texto) => {
  assert.equal((await api('POST', `/api/sesiones/${sesion}/mensaje`, {texto})).estado, 202);
  await hasta('turno libre', async () => (await api('GET', '/api/sesiones')).json().find(s => s.id === sesion && !s.ocupado));
};

try {
  await hasta('servidor', () => fetch(URL_).then(r => r.ok, () => false), 30000);
  const sesion = (await api('GET', '/api/sesiones')).json()[0].id;

  // El director principal ve los agentes instalados e importa en vez de inventar.
  await pedir(sesion, 'arma un sistema de videos');
  const s = await hasta('propuesto', sistema);
  assert.equal(s.importado.agente, 'director-falso');
  assert.deepEqual(s.equipo.map(e => [e.id, e.escribe]), [['director-falso-obrero', true], ['revisor-falso', false]]);
  assert.equal(s.en_carpeta, true);
  assert.equal(s.presupuesto.minutos, 2880);
  console.log('ok · importado desde su flujo real');

  const c = (await api('GET', `/api/sistemas/${s.id}/chequeo`)).json();
  assert.equal(c.ok, true, JSON.stringify(c));
  assert.equal(c.modo, 'carpeta');
  console.log('ok · chequeo previo');

  // Conectar un MCP registrado a un sistema ya importado: lo recibe quien produce, no el revisor.
  mkdirSync(join(orq, 'mcp'), {recursive: true});
  writeFileSync(join(orq, 'mcp', 'estudio-beta.json'), JSON.stringify({mcpServers: {'estudio-beta': {type: 'stdio', command: 'no-existe', args: []}}}));
  assert.notEqual((await api('PUT', `/api/sistemas/${s.id}`, {usar_mcp: ['inventado']})).estado, 200, 'uno sin registrar se rechaza');
  const conecta = await api('PUT', `/api/sistemas/${s.id}`, {usar_mcp: ['estudio-beta']});
  assert.equal(conecta.estado, 200, conecta.texto);
  assert.deepEqual((await sistema()).equipo.map(e => e.mcp), [['estudio-beta'], []]);
  assert.equal((await api('PUT', `/api/sistemas/${s.id}`, {usar_mcp: []})).estado, 200);
  assert.equal((await api('POST', '/api/estudio')).estado, 404, 'sin Estudio instalado no abre nada');
  console.log('ok · MCP nuevo solo para quien produce');

  let t0 = Date.now();
  assert.equal((await api('POST', `/api/sistemas/${s.id}/lanzar`, {})).estado, 200);
  assert.equal((await sistema()).fase, 'listo');
  assert.equal((await api('POST', `/api/sistemas/${s.id}/tarea`, {tarea: 'haz P05'})).estado, 200);
  await hasta('entrega', async () => ['espera', 'listo', 'error'].includes((await sistema()).fase) && (await sistema()).entrega);
  let x = await sistema();
  assert.equal(x.fase, 'espera', x.motivo);
  console.log(`ok · tarea sobre 4000 binarios en ${Math.round((Date.now() - t0) / 1000)} s`);
  assert.equal(readFileSync(join(medios, 'guion.md'), 'utf8').trim(), 'guion de P05', 'trabaja en la carpeta real');
  assert.deepEqual(x.entrega.archivos, ['A guion.md'], 'solo texto: still.png no entra');

  assert.equal((await api('POST', `/api/sistemas/${s.id}/aprobar`, {})).estado, 200);
  x = await sistema();
  assert.equal(x.metricas.length, 1);
  assert.equal(x.metricas[0].aprobada, true);
  assert.equal(x.resumen[0].aprobadas, 1);
  console.log('ok · métricas de la versión');

  await pedir(sesion, 'anota una lección');
  t0 = Date.now();
  assert.equal((await api('POST', `/api/sistemas/${s.id}/tarea`, {tarea: 'haz P06'})).estado, 200);
  await hasta('segunda entrega', async () => ['espera', 'listo', 'error'].includes((await sistema()).fase));
  assert.match(readFileSync(recibido, 'utf8'), /Lecciones de tareas anteriores[^]{0,200}LECCION-UNO/, 'la lección se inyecta');
  console.log('ok · lección inyectada en la tarea siguiente');

  const definicion = () => readFileSync(join(casa, '.claude', 'agents', 'director-falso.md'), 'utf8');
  const original = definicion();
  await pedir(sesion, 'reescribe su definición');
  x = await sistema();
  assert.deepEqual([x.version, x.versiones.map(v => v.nota)], [2, ['primera', 'segunda']]);
  assert.ok(definicion().includes('Cuerpo segunda') && definicion().startsWith('---'), 'la cabecera (permisos) no se toca');
  assert.equal((await api('POST', `/api/sistemas/${s.id}/volver-version`, {version: 0})).estado, 200);
  assert.equal(definicion(), original, 'quedó como en la v0');
  console.log('ok · versiones: dos cambios y vuelta a la v0');

  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const pag = await (await nav.newContext({viewport: {width: 1400, height: 900}})).newPage();
  await pag.addInitScript(() => localStorage.setItem('lince.sistemas-abiertos', '{"*":true}')); // v29: tarjetas de Sistemas desplegadas
  const errores = [];
  pag.on('pageerror', e => errores.push(e.message));
  await pag.goto(URL_);
  await pag.keyboard.press('Escape');
  await pag.click('button.d-tab[aria-label="Sistemas"]');
  await pag.waitForSelector('.ag-cheq li', {timeout: 30000}).catch(() => {});
  await pag.locator('summary:has-text("Versiones y métricas")').click();
  await dormir(2000);
  if (process.env.CAPTURA) await pag.screenshot({path: join(process.env.CAPTURA, 'captura-v26-8-medios.png')});
  assert.deepEqual(errores, []);
  console.log('ok · tarjeta\nTODO OK');
} finally {
  await nav?.close();
  srv.kill();
}
