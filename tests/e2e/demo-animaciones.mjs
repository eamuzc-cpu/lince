// Demo en bucle de las 15 animaciones de v13, para verlas a ojo. Lanza un Lince AISLADO (puerto, carpeta y datos temporales:
// no toca tus sesiones ni tu configuración), abre el navegador con ventana y repite un guion de eventos simulados con un
// rótulo arriba que dice cuál se está mostrando. Ctrl+C o cerrar la ventana termina y limpia todo.
//
//   node tests/e2e/demo-animaciones.mjs        (o demo-animaciones.ps1)      Variables: VUELTAS=n (por defecto infinito), PAUSA=ms (3000),
//                                                                             LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR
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
if (!existsSync(exe)) { console.error(`falta ${exe}: corre cargo build --release`); process.exit(1); }
if (!core) { console.error('no encuentro playwright-core: define PLAYWRIGHT_CORE'); process.exit(1); }
if (!navegador) { console.error('no encuentro Edge ni Chrome: define NAVEGADOR'); process.exit(1); }
const {chromium} = createRequire(import.meta.url)(core);
const VUELTAS = Number(process.env.VUELTAS ?? 0) || Infinity, PAUSA = Number(process.env.PAUSA ?? 3000);
const dormir = ms => new Promise(r => setTimeout(r, ms));

const PUERTO = 7994, URL = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-demo-'));
for (const d of ['proyecto', 'proyecto2', 'local']) mkdirSync(join(tmp, d));
writeFileSync(join(tmp, 'proyecto', 'demo.txt'), 'hola\n'); // el árbol de Archivos lee esta carpeta
const toml = readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(join(tmp, 'proyecto'))}`);
writeFileSync(join(tmp, 'lince.toml'), toml);
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});
const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});

let nav = null, terminando = false;
async function limpiar(codigo) {
  if (terminando) return; terminando = true;
  try { await nav?.close(); } catch { /* ya cerrado */ }
  srv.kill(); await dormir(400);
  try { rmSync(tmp, {recursive: true, force: true}); } catch { /* Windows aún lo usa: es temporal */ }
  process.exit(codigo);
}
process.on('SIGINT', () => limpiar(0));
process.on('SIGTERM', () => limpiar(0));

const errores = [];
try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aún no escucha */ } await dormir(200); }
  const put = (ruta, cuerpo) => fetch(`${URL}${ruta}`, {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify(cuerpo)});
  await put('/api/config/apariencia', {velocidad_orbitas: 1, auto_rotacion: true, densidad_estrellas: 1, mostrar_etiquetas: true, tamano_fuente: 100, movimiento: 'animado'});
  await fetch(`${URL}/api/sesiones`, {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({carpeta: join(tmp, 'proyecto2')})}); // 2.ª pestaña (animación 11)

  nav = await chromium.launch({executablePath: navegador, headless: false, args: ['--window-size=1616,990', '--window-position=40,20']});
  nav.on('disconnected', () => limpiar(0));
  const ctx = await nav.newContext({viewport: {width: 1600, height: 900}});
  await ctx.addInitScript(() => { // el rótulo vuelve a ponerse tras cada recarga
    addEventListener('DOMContentLoaded', () => {
      const r = document.createElement('div');
      r.style.cssText = 'position:fixed;top:10px;left:50%;transform:translateX(-50%);z-index:2147483647;padding:8px 18px;border:1px solid #E59A38;border-radius:6px;background:rgba(11,13,14,.92);color:#EDE8DC;font:600 15px/1.2 ui-monospace,Consolas,monospace;pointer-events:none;letter-spacing:.02em;box-shadow:0 4px 18px rgba(0,0,0,.6)';
      r.id = 'rotulo-demo'; r.textContent = 'demo de animaciones v13…'; document.documentElement.append(r);
      window.__rotulo = t => { r.textContent = t; };
    });
  });
  await ctx.addInitScript(() => localStorage.setItem('lince.sin-aviso-carpeta', 'true')); // sin el aviso de «carpeta con Lince»
  const pag = await ctx.newPage();
  pag.on('pageerror', e => errores.push(`pageerror: ${e.message}`));
  pag.on('console', m => { if (m.type() === 'error') errores.push(`console: ${m.text()}`); });
  pag.on('close', () => limpiar(0));

  const cargar = async () => {
    await pag.goto(URL);
    await pag.waitForFunction(() => window.__lince?.activa?.S.cargado && window.__lince.M.ok, null, {timeout: 30000});
  };
  await cargar();
  const ids = await pag.evaluate(() => [...window.__lince.M.nodos.keys()]);
  const [a, b, c, nuevo] = ids;
  const conCuenta = await pag.evaluate(ids => ids.find(id => ['claude', 'gemini', 'deepseek'].includes(window.__lince.cfg.porId.get(id).proveedor)) ?? ids[0], ids);
  const proveedor = await pag.evaluate(id => window.__lince.cfg.porId.get(id).proveedor, conCuenta);

  // Un evento como lo mandaría el servidor (ts = ahora: así cuenta como «en vivo»).
  let n = 100000, orden = 5000, usd = 0.0123, vuelta = 0;
  const ev = e => pag.evaluate(e => { const l = window.__lince; l.procesar(l.activa, {...e, ts: Date.now(), sesion: l.activa.id}); }, {...e, n: ++n});
  const js = (f, arg) => pag.evaluate(f, arg);
  const reposo = () => Promise.all(ids.map(agente => ev({t: 'estado', agente, estado: 'inactivo'})));
  const ordenA = async (para, texto) => { const o = ++orden; await ev({t: 'orden', orden_id: o, de: 'director', para, texto}); return o; };
  const resultado = (o, de, ok, extra = {}) => ev({t: 'resultado', orden_id: o, de, ok, resumen: ok ? 'listo' : 'falló', texto: ok ? 'listo' : 'falló', ...extra});
  const gasto = () => ev({t: 'gasto', gasto: {usd: (usd += 0.0057), tokens_in: Math.round(usd * 2e6), tokens_out: Math.round(usd * 4e5), estimado: false, nivel: 'ok', fraccion: 0, limite: {usd: 0, tokens: 0}}});
  const vistaDe = lugar => js(lugar => window.__lince.mostrarModulo(lugar), lugar);

  const PASOS = [
    ['Estela de órdenes', async () => {
      await Promise.all([a, b].map(agente => ev({t: 'estado', agente, estado: 'trabajando'})));
      await ordenA(a, 'escribe la calculadora'); await dormir(500); await ordenA(b, 'revisa los tests');
    }],
    ['Orbe «pensando» (ondula al razonar, gira al escribir)', async () => {
      await reposo(); await ev({t: 'estado', agente: c, estado: 'trabajando'});
      await dormir(1800); await ev({t: 'log', agente: c, orden_id: 0, texto: 'escribiendo…'});
    }],
    ['Onda de archivo tocado', async () => {
      await reposo();
      for (const [agente, ruta] of [[a, 'src/calculadora.js'], [b, 'src/tests/suma.test.js']]) { await ev({t: 'tocado', ruta, accion: 'modificado', toque: {tipo: 'modificado', agente, ts: Date.now(), veces: 1, ck: null}}); await dormir(700); }
    }],
    ['Fin de tarea (destello y chispas · fallo: tiembla en rojo)', async () => {
      const o1 = await ordenA(a, 'termina bien'), o2 = await ordenA(b, 'va a fallar');
      await dormir(1300); await resultado(o1, a, true); await resultado(o2, b, false);
    }],
    ['Agente nuevo (nace del núcleo en espiral)', async () => { await js(id => window.__lince.M.nacer(id), nuevo); }],
    ['Cuota agotándose y rotación de cuenta (halo y barrido)', async () => {
      const cuenta = (nombre, color, usado) => ({proveedor, cuenta_id: nombre, nombre, estado: 'ok', motivo: null, actualizado: Date.now() / 1000, disponible: true, saldo_monetario: null,
        ventanas: [{id: '5h', etiqueta: '5 h', usado, nivel: usado > .8 ? 'berm' : 'ambar', reinicia: 0, reinicia_texto: null}], color});
      await js(p => { const l = window.__lince; l.CTA.datos = {cuentas: [{nombre: 'Principal', color: '#E59A38'}, {nombre: 'Respaldo', color: '#4CC9B0'}]}; l.recibirSaldos({lista: [p], sin_cuota: {}}); }, cuenta('Principal', '#E59A38', .15));
      await dormir(700);
      for (const u of [.45, .75, .92]) { await js(p => window.__lince.recibirSaldos({lista: [p], sin_cuota: {}}), cuenta('Principal', '#E59A38', u)); await dormir(550); }
      await ev({t: 'rotacion', agente: conCuenta, de: 'Principal', a: 'Respaldo', motivo: 'agotada'});
      await js(p => window.__lince.recibirSaldos({lista: [p], sin_cuota: {}}), cuenta('Respaldo', '#4CC9B0', .1));
    }],
    ['Texto en streaming (cursor que respira, palabra a palabra)', async () => {
      await js(() => window.__lince.M.enfocar(null));
      const frase = 'Voy a repartir el trabajo: la calculadora primero, después los tests y al final el README con ejemplos de uso.'.split(' ');
      let t = ''; for (const w of frase) { t += (t ? ' ' : '') + w; await ev({t: 'chat_delta', texto: t}); await dormir(150); }
      await dormir(500); await ev({t: 'chat_delta', texto: ''}); await ev({t: 'chat', de: 'director', texto: t});
    }],
    ['Tarjeta que se despliega desde el orbe hacia el chat', async () => { await ordenA(c, 'prepara el README con ejemplos'); }],
    ['Bloques de código (barrido de luz · copiar con check)', async () => {
      await ev({t: 'chat', de: 'director', texto: 'Así queda la función:\n\n```js\nconst suma = (a, b) => a + b;\nexport default suma;\n```'});
      await dormir(1500);
      await js(() => { navigator.clipboard.writeText = async () => {}; [...document.querySelectorAll('.md-copiar')].at(-1)?.click(); });
    }],
    ['Diff animado (entra en verde · se tacha y colapsa)', async () => {
      await js(() => {
        const l = window.__lince; l.mostrarModulo('insp');
        document.getElementById('i-flujo').replaceChildren(l.vistaDoc({tipo: 'diff', texto: '@@ -1,5 +1,6 @@\n-const suma = (a, b) => {\n-  return a + b;\n-};\n+const suma = (a, b) => a + b;\n+const resta = (a, b) => a - b;\n function main() {\n-  console.log(suma(1, 2));\n+  console.log(suma(1, 2), resta(3, 1));\n }'}));
      });
    }],
    ['Pestañas con indicador líquido', async () => {
      await js(() => document.querySelectorAll('#tabs .tab')[1]?.click()); await dormir(1300);
      await js(() => document.querySelectorAll('#tabs .tab')[0]?.click());
    }],
    ['Árbol de Archivos (late con el color del agente)', async () => {
      await js(() => window.__lince.mostrarModulo('arch')); await dormir(900);
      await ev({t: 'tocado', ruta: 'demo.txt', accion: 'modificado', toque: {tipo: 'modificado', agente: b, ts: Date.now(), veces: 1, ck: null}});
      await dormir(900); await ev({t: 'tocado', ruta: 'demo.txt', accion: 'modificado', toque: {tipo: 'modificado', agente: a, ts: Date.now(), veces: 2, ck: null}});
    }],
    ['Barra de gasto (odómetro)', async () => { for (let i = 0; i < 3; i++) { await gasto(); await dormir(850); } }],
    ['Checkpoint creado (flash y foto que vuela a Cambios)', async () => {
      await js(() => window.__lince.mostrarModulo('camb'));
      const o = await ordenA(a, 'edita la calculadora'); await dormir(600);
      await resultado(o, a, true, {escribe: true, cambios: {n: ++orden, archivos: [{estado: 'M', ruta: 'src/calculadora.js', mas: 12, menos: 3}], mas: 12, menos: 3}});
    }],
    ['Tests: barra verde/roja y confeti si pasan todos', async () => {
      const run = ++orden;
      await ev({t: 'tests', run, comando: 'cargo test', pide: 'usuario'});
      for (let i = 1; i <= 5; i++) { await ev({t: 'tests_avance', run, hechos: i * 4, total: 20, fallan: i >= 3 ? 1 : 0, linea: `test modulo::caso_${i} ... ${i >= 3 && i < 4 ? 'FAILED' : 'ok'}`}); await dormir(260); }
      await ev({t: 'tests_fin', run, ok: false, motivo: '', resumen: {pasan: 19, fallan: 1, total: 20, fallos: []}, ms: 4200});
      await dormir(700);
      const run2 = ++orden;
      await ev({t: 'tests', run: run2, comando: 'cargo test', pide: 'director'});
      for (let i = 1; i <= 5; i++) { await ev({t: 'tests_avance', run: run2, hechos: i * 4, total: 20, fallan: 0, linea: `test modulo::caso_${i} ... ok`}); await dormir(260); }
      await ev({t: 'tests_fin', run: run2, ok: true, motivo: '', resumen: {pasan: 20, fallan: 0, total: 20, fallos: []}, ms: 3900});
    }],
  ];

  console.log(`Demo en marcha (${PASOS.length} animaciones por vuelta). Ctrl+C o cierra la ventana para terminar.`);
  while (!terminando && vuelta < VUELTAS) {
    vuelta++;
    await reposo(); await js(() => { window.__lince.mostrarModulo('chat'); window.__lince.mostrarModulo('mem'); });
    for (const [i, [titulo, paso]] of PASOS.entries()) {
      if (terminando) break;
      const t0 = Date.now();
      await js(t => window.__rotulo?.(t), `${i + 1}/${PASOS.length} · ${titulo}`);
      await paso();
      await dormir(Math.max(PAUSA - (Date.now() - t0), 600));
    }
    console.log(`vuelta ${vuelta} completa · errores de consola: ${errores.length}`);
    if (vuelta < VUELTAS) { await cargar(); } // recarga: limpia el chat simulado para no acumular
  }
  if (errores.length) console.error(errores.join('\n'));
  await limpiar(errores.length ? 1 : 0);
} catch (e) {
  if (!terminando) { console.error('demo FALLÓ:', e.message ?? e); if (errores.length) console.error(errores.join('\n')); await limpiar(1); }
}
