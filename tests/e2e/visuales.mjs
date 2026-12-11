// Visuales v30: palabras que se desprenden, resultado flotante, hilos de impacto, gravedad por carga, el director que escucha,
// cielo según la hora, destello entre sectores, cámara directora y larga exposición del turno.
//   GPU=1 CAPTURA=<carpeta> node tests/e2e/visuales.mjs
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync} from 'node:fs';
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

const PUERTO = 7996, URL_ = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-vis-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto');
for (const d of [orq, proyecto, join(tmp, 'local'), join(tmp, 'casa')]) mkdirSync(d, {recursive: true});
writeFileSync(join(proyecto, 'uno.md'), '# Uno\n\nVer [[dos]] y [[tres]].\n');
writeFileSync(join(proyecto, 'dos.md'), '# Dos\n\nVuelve a [[uno]].\n');
writeFileSync(join(proyecto, 'tres.md'), '# Tres\n');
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
nombre = "Explorador"
modelo_id = "falso"
rol = "x"
[[agentes]]
id = "b"
nombre = "Implementador"
modelo_id = "falso"
rol = "y"
`);
const srv = spawn(exe, ['--sin-ventana'], {cwd: orq, env: {...process.env, USERPROFILE: join(tmp, 'casa'), LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
process.on('exit', () => { try { srv.kill(); } catch { /* ya salió */ } });
let nav;
try {
  for (const t0 = Date.now(); Date.now() - t0 < 30000;) { if (await fetch(URL_).then(r => r.ok, () => false)) break; await dormir(300); }
  nav = await chromium.launch({executablePath: navegador, headless: !gpu, args: gpu ? [] : ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const pag = await (await nav.newContext({viewport: {width: 1400, height: 900}, acceptDownloads: true})).newPage();
  const errores = [];
  pag.on('pageerror', e => errores.push(e.message));
  await pag.goto(URL_);
  await pag.waitForFunction(() => window.__lince?.M.ok, null, {timeout: 60000});
  const esperar = async (f, ms = 15000) => { for (const t0 = Date.now(); Date.now() - t0 < ms; await dormir(150)) { const v = await f(); if (v) return v; } throw new Error('tiempo agotado'); };
  const captura = n => process.env.CAPTURA ? pag.screenshot({path: join(process.env.CAPTURA, `captura-vis-${n}.png`)}) : null;
  const ef = () => pag.evaluate(() => window.__lince.M.efectos);
  await pag.evaluate(() => { window.__lince.M.controles.autoRotate = false; window.__lince.M.autoRot = false; });
  await dormir(1500);

  // 7. El director te escucha: cada tecla marca M.tecla; enviar lanza la onda.
  await pag.click('#txt'); await pag.keyboard.type('hola director', {delay: 40});
  assert.ok(await pag.evaluate(() => window.__lince.M.tecla > 0), 'las teclas llegan al sol');
  await pag.keyboard.press('Enter');
  await esperar(async () => (await ef()).oir >= 1);
  console.log('ok · el director late con las teclas y recibe el mensaje con una onda');

  // 1. Palabras que se desprenden del orbe.
  await pag.evaluate(() => { const v = window.__lince.M.vis; for (let i = 0; i < 4; i++) v.texto('a', 'leyendo sesion.rs para encontrar dónde se guarda el estado'); });
  await esperar(async () => (await ef()).palabras >= 3);
  await dormir(500); await captura('1-palabras');
  assert.ok(await pag.locator('.vis-pal').count() > 0, 'hay palabras en pantalla');
  console.log('ok · las palabras salen del orbe');

  // 2. Resultado flotante: aparece junto al orbe y se va solo.
  await pag.evaluate(() => window.__lince.M.vis.resultado('a', {ok: true, texto: '## Encontré 3 lugares\nconfig.rs, sesion.rs y memoria.rs\nEl más usado es sesion.rs\nresto', orden: 'x'}));
  await pag.waitForSelector('.vis-res', {state: 'visible'});
  assert.equal(await pag.locator('.vis-res span').count(), 3, 'las 3 primeras líneas del resultado (el título va aparte)');
  await captura('2-resultado');
  await esperar(async () => (await pag.locator('.vis-res').count()) === 0, 10000);
  console.log('ok · la tarjeta del resultado aparece y se va a los 7 s');

  // 5. Gravedad por carga: trabajando se acerca al director; libre vuelve.
  const radio = () => pag.evaluate(() => { const nd = window.__lince.M.principal.nodos.get('b'); return {d: Math.hypot(nd.mesh.position.x, nd.mesh.position.z), r: nd.r}; });
  await pag.evaluate(() => { window.__lince.M.principal.nodos.get('b').estado = 'trabajando'; });
  await esperar(async () => { const x = await radio(); return x.d < x.r * .76; }, 8000);
  await captura('3-gravedad');
  await pag.evaluate(() => { window.__lince.M.principal.nodos.get('b').estado = 'inactivo'; });
  await esperar(async () => { const x = await radio(); return x.d > x.r * .97; }, 15000);
  console.log('ok · con trabajo el orbe se acerca al director y libre vuelve a su órbita');

  // Vistas: dos botones. Solo 3D esconde los paneles y el mismo botón los devuelve.
  const vistas = async id => { if (!(await pag.isVisible(id))) await pag.click('#desp-vistas .tb-desp-btn'); await pag.click(id); };
  assert.equal(await pag.isVisible('#btn-solo'), false, 'las vistas van plegadas en un solo botón');
  await pag.click('#desp-vistas .tb-desp-btn');
  assert.equal(await pag.locator('#desp-vistas-items .tb-btn').count(), 2, 'dos vistas: solo 3D y cine');
  await vistas('#btn-solo');
  await esperar(async () => pag.evaluate(() => document.body.classList.contains('solo')));
  assert.equal(await pag.getAttribute('#btn-solo', 'aria-pressed'), 'true');
  await vistas('#btn-solo');
  await esperar(async () => pag.evaluate(() => !document.body.classList.contains('solo')));
  assert.equal(await pag.getAttribute('#btn-solo', 'aria-pressed'), 'false');
  await pag.keyboard.press('Escape');
  const lienzo = await pag.locator('#mapa3d canvas').first().boundingBox();
  console.log('ok · Solo 3D esconde los paneles y el mismo botón los devuelve');

  // v31 · Huella de herramientas, diff, faro, mensaje ↔ orbe, flechas al borde y masa del sol por cuota.
  const dg = () => pag.evaluate(() => window.__lince.M.vis.diagnostico());
  await pag.evaluate(() => { const v = window.__lince.M.vis; for (const n of ['Read', 'Grep', 'Edit', 'Bash']) v.herramienta('a', n); });
  assert.equal((await dg()).huellas, 3, 'leer (Read y Grep), editar y ejecutar: 3 satélites');
  await pag.evaluate(() => window.__lince.M.vis.diff('a', {archivos: [{ruta: 'src/sesion.rs', mas: 12, menos: 3}, {ruta: 'ui/api.js', mas: 4, menos: 0}], mas: 16, menos: 3}));
  await pag.waitForSelector('.vis-diff', {state: 'visible'});
  assert.match(await pag.textContent('.vis-diff'), /sesion\.rs\+12−3/);
  await pag.evaluate(() => { window.__lince.M.principal.nodos.get('b').estado = 'necesita_ayuda'; });
  await esperar(async () => (await dg()).faros === 1);
  await dormir(600); await captura('8-huella-diff-faro');
  await pag.evaluate(() => { const M = window.__lince.M; M.vis.apagarHuellas('a'); M.principal.nodos.get('b').estado = 'inactivo'; });
  await esperar(async () => (await dg()).huellas === 0 && (await dg()).faros === 0);
  console.log('ok · huella de herramientas, diff junto al orbe y faro de permiso');

  await pag.waitForSelector('#msgs .msg.director[data-agente]', {timeout: 15000});
  await pag.hover('#msgs .msg.director[data-agente]');
  await pag.waitForSelector('.vis-aura', {state: 'visible'});
  await pag.mouse.move(5, 5);
  await esperar(async () => !(await pag.isVisible('.vis-aura')));
  console.log('ok · el cursor sobre un mensaje del director ilumina su orbe');

  await pag.evaluate(() => { window.__lince.M.principal.nodos.get('a').estado = 'trabajando'; window.__lince.M.irASector('memoria'); });
  await esperar(async () => pag.evaluate(() => !window.__lince.M.vuelo));
  await esperar(async () => (await dg()).flechas >= 1, 5000);
  await captura('9-flecha');
  await pag.click('.vis-flecha');
  await esperar(async () => pag.evaluate(() => window.__lince.M.sector === 'orbes' && !window.__lince.M.vuelo), 10000);
  await pag.evaluate(() => { window.__lince.M.principal.nodos.get('a').estado = 'inactivo'; });
  console.log('ok · flecha al borde hacia el equipo trabajando; clic vuelve a él');

  const renaceAntes = (await ef()).renace ?? 0;
  await pag.evaluate(() => { window.__lince.M.restante = .08; }); await dormir(2500); await captura('10-sol-sin-cuota');
  await pag.evaluate(() => { window.__lince.M.restante = 1; });
  await esperar(async () => ((await ef()).renace ?? 0) > renaceAntes);
  await dormir(500); await captura('11-sol-renace');
  console.log('ok · el sol pierde masa y enrojece sin cuota; al renovarse renace');

  // Gráficos Bajo / Medio / Alto en Configuración › Apariencia: cambia el nivel en vivo y Bajo apaga los adornos.
  await pag.evaluate(() => window.__lince.abrirConfiguracion('apariencia'));
  await pag.click('.cfg-nivel[data-n=bajo]');
  await esperar(async () => pag.evaluate(() => window.__lince.M.nivel() === 1));
  assert.equal(await pag.getAttribute('.cfg-nivel[data-n=bajo]', 'aria-checked'), 'true');
  await pag.evaluate(() => window.__lince.M.vis.herramienta('a', 'Read'));
  assert.equal((await dg()).huellas, 0, 'en Bajo no salen satélites de herramientas');
  await pag.click('.cfg-nivel[data-n=medio]');
  await esperar(async () => pag.evaluate(() => window.__lince.M.nivel() === 2));
  await pag.keyboard.press('Escape');
  console.log('ok · gráficos Bajo / Medio / Alto se guardan al momento y Bajo apaga los adornos');

  // Paneles: un botón despliega los tres cajones.
  assert.equal(await pag.isVisible('#t-izq'), false);
  await pag.click('#desp-paneles .tb-desp-btn');
  assert.ok(await pag.isVisible('#t-izq') && await pag.isVisible('#t-abajo') && await pag.isVisible('#t-der'), 'el botón de paneles despliega los tres');
  await pag.keyboard.press('Escape');
  assert.equal(await pag.isVisible('#t-izq'), false, 'Esc los recoge');
  console.log('ok · paneles y vistas plegados en un botón cada uno');

  // Cine: una vuelta lenta de 15 s en cada sitio y salta al siguiente; tocar el mapa lo detiene.
  await vistas('#btn-cine');
  assert.equal(await pag.getAttribute('#btn-cine', 'aria-pressed'), 'true');
  await esperar(async () => pag.evaluate(() => window.__lince.M.toma?.dur === 15 && window.__lince.M.toma.lineal), 12000);
  const sitio0 = await pag.evaluate(() => window.__lince.M.cine.actual());
  await esperar(async () => pag.evaluate(a => window.__lince.M.cine.actual() !== a, sitio0), 26000);
  await dormir(1500); await captura('4-cine');
  await pag.mouse.click(lienzo.x + 30, lienzo.y + lienzo.height - 30);
  assert.equal(await pag.getAttribute('#btn-cine', 'aria-pressed'), 'false', 'tocar el mapa detiene el cine');
  await pag.evaluate(() => window.__lince.M.irASector('orbes'));
  await esperar(async () => pag.evaluate(() => !window.__lince.M.vuelo), 8000);
  console.log(`ok · cine: vuelta lenta de 15 s en ${sitio0} y salto al siguiente; tocar el mapa lo detiene`);

  // 12. Larga exposición: los viajes del turno quedan; al terminar se ofrece guardar la imagen.
  await pag.evaluate(() => { const v = window.__lince.M.vis; v.turnoEmpieza(); for (const [id, c] of [['a', '#E59A38'], ['b', '#E59A38'], ['a', '#4CC9B0'], ['b', '#4CC9B0'], ['a', '#E59A38']]) v.trazo(id, c); v.turnoTermina(); });
  await pag.waitForSelector('.vis-expo', {state: 'visible'});
  await captura('5-exposicion');
  await pag.click('.vis-expo button:has-text("Guardar imagen")');
  await esperar(async () => (await ef()).capturas >= 1);
  const imagenes = join(tmp, 'casa', 'Pictures', 'Lince'), png = readdirSync(imagenes);
  assert.equal(png.length, 1); assert.match(png[0], /^lince-turno-\d{4}-\d\d-\d\d-\d{4}\.png$/);
  console.log(`ok · larga exposición guardada en Imágenes\\Lince\\${png[0]}`);

  // 8. Cielo según la hora: tinte aplicado y tenue.
  const tinte = await pag.evaluate(() => window.__lince.M.cielo.material.color.toArray());
  assert.ok(tinte.every(v => v > .85 && v < 1.15), `tinte tenue (${tinte.map(v => v.toFixed(2))})`);
  console.log('ok · el cielo tiene el tinte de la hora, muy tenue');

  // 10 + 3. Destello al cambiar de sector; en Archivos, editar una nota tiende hilos a sus enlazadas.
  await pag.evaluate(() => window.__lince.M.irASector('archivos'));
  await dormir(400); await captura('6-destello');
  await esperar(async () => (await ef()).destello > 0);
  await esperar(async () => pag.evaluate(() => !window.__lince.M.vuelo && (window.__lince.CONST?.medidas()?.nodos ?? 0) > 0), 30000);
  const hilos = await pag.evaluate(r => window.__lince.CONST.impacto(r), join(proyecto, 'uno.md'));
  assert.equal(hilos, 2, 'uno.md enlaza con dos y tres');
  await dormir(300); await captura('7-impacto');
  console.log('ok · destello entre sectores; editar uno.md tiende 2 hilos de impacto');

  // Anillos de cuota: la semana siempre en el aro grande aunque la sesión de 5 h esté más usada.
  const aros = await pag.evaluate(() => {
    window.__lince.recibirSaldos({lista: [{proveedor: 'claude', nombre: 'Cuenta', estado: 'ok', ventanas: [
      {id: '5h', usado: .9, etiqueta: 'Sesión 5 h', nivel: 'alto'}, {id: 'semana', usado: .2, etiqueta: 'Semana', nivel: 'bajo'}]}]});
    const svg = document.querySelector('#saldos .anillo');
    return ['ext', 'int'].map(k => svg.querySelector(`.arco.${k}`).style.strokeDashoffset);
  });
  assert.deepEqual(aros, ['80', '10'], 'aro exterior = semana (20 %), interior = 5 h (90 %)');
  console.log('ok · anillo de cuota: semana afuera, 5 h adentro');

  console.log(errores.length ? `ERRORES: ${errores.join(' | ')}` : 'sin errores en la página');
  assert.equal(errores.length, 0);
  console.log('TODO OK');
} finally {
  await nav?.close();
  srv.kill();
  if (!process.env.CONSERVAR) { await dormir(1500); try { rmSync(tmp, {recursive: true, force: true, maxRetries: 8, retryDelay: 500}); } catch { /* queda para la próxima limpieza */ } }
}
