// Capturas del README: todas las herramientas sobre un proyecto inventado (una cafetería). Nada sale de tu equipo real:
// HOME falso y carpeta de demostración fuera de tu usuario, porque la ruta se ve en las fotos.
//   node herramientas/capturas-readme.mjs <salida>      Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, DEMO (D:/demo)
import {execFileSync, spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {existsSync, mkdirSync, rmSync, writeFileSync} from 'node:fs';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const salida = resolve(process.argv[2] ?? join(raiz, 'target', 'capturas'));
mkdirSync(salida, {recursive: true});
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'release', 'lince.exe');
const core = process.env.PLAYWRIGHT_CORE ?? [
  join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'),
  join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core'),
].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
const {chromium} = createRequire(import.meta.url)(core);
const dormir = ms => new Promise(r => setTimeout(r, ms));

const PUERTO = 7985, URL_ = `http://127.0.0.1:${PUERTO}`, tmp = resolve(process.env.DEMO ?? 'D:/demo');
if (existsSync(tmp)) { console.error(`${tmp} ya existe: elige otra carpeta con DEMO`); process.exit(1); } // al final se borra: nunca una tuya
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'cafeteria'), sis = join(orq, 'memoria', 'sistemas');
for (const d of [sis, join(proyecto, 'docs'), join(proyecto, 'src', 'web'), join(proyecto, 'tests'), join(proyecto, 'informes'), join(tmp, 'local'), join(tmp, 'casa')]) mkdirSync(d, {recursive: true});
const en = (n, t) => writeFileSync(join(proyecto, n), t);
const caja1 = `// Caja de la cafetería: suma el pedido y calcula el vuelto.
import { precios } from './precios.js';

export function total(pedido) {
  let suma = 0;
  for (const linea of pedido) {
    suma += precios[linea.producto] * linea.cantidad;
  }
  return suma;
}

export function vuelto(pedido, pagado) {
  return pagado - total(pedido);
}
`;
const caja2 = `// Caja de la cafetería: suma el pedido y calcula el vuelto.
import { precios } from './precios.js';

const DESCUENTO_SOCIO = 0.1;

export function total(pedido, { socio = false } = {}) {
  const suma = pedido.reduce((acumulado, linea) => {
    const precio = precios[linea.producto];
    if (precio === undefined) throw new Error(\`Producto sin precio: \${linea.producto}\`);
    return acumulado + precio * linea.cantidad;
  }, 0);
  return socio ? Math.round(suma * (1 - DESCUENTO_SOCIO)) : suma;
}

export function vuelto(pedido, pagado, opciones) {
  const debe = total(pedido, opciones);
  if (pagado < debe) throw new Error('Falta dinero');
  return pagado - debe;
}
`;
en('package.json', '{\n  "name": "cafeteria",\n  "type": "module",\n  "scripts": { "test": "node --test" }\n}\n');
en('src/precios.js', "export const precios = { espresso: 1800, latte: 2600, medialuna: 1200, jugo: 2400 };\n");
en('src/caja.js', caja1);
en('src/inventario.js', "import { precios } from './precios.js';\n\nexport const agotados = (stock) => Object.keys(precios).filter((p) => !stock[p]);\n");
en('tests/caja.test.js', "import test from 'node:test';\nimport assert from 'node:assert/strict';\nimport { total, vuelto } from '../src/caja.js';\n\nconst pedido = [{ producto: 'latte', cantidad: 2 }];\ntest('suma el pedido', () => assert.equal(total(pedido), 5200));\ntest('da el vuelto', () => assert.equal(vuelto(pedido, 10000), 4800));\n");
en('informes/ventas.py', 'import csv\nimport os\nfrom collections import Counter\n\n\ndef mas_vendidos(ruta, n=3):\n    """Los n productos más vendidos del día."""\n    cuenta = Counter()\n    with open(ruta, encoding="utf-8") as archivo:\n        for fila in csv.DictReader(archivo):\n            cuenta[fila["producto"]] += int(fila["cantidad"])\n    return cuenta.most_common(n)\n\n\nif __name__ == "__main__":\n    print(mas_vendidos("ventas.csv"), totl)\n');
en('docs/plan.md', '# Plan de la cafetería\n\nUna caja simple que funcione **sin internet**.\n\n## Esta semana\n\n- [x] Sumar el pedido y dar el vuelto\n- [x] Descuento para socios\n- [ ] Aviso de productos agotados\n\n| Producto | Precio |\n|---|---|\n| Espresso | $1.800 |\n| Latte | $2.600 |\n| Medialuna | $1.200 |\n\n> Cada cambio pasa por el Revisor antes de integrarse.\n\n```js\ntotal([{ producto: "latte", cantidad: 2 }]); // 5200\n```\n');
en('README.md', '# Cafetería\n\nCaja, inventario e informes.\n');
en('src/web/index.html', `<!DOCTYPE html>
<html lang="es">
<head>
<meta charset="utf-8"><title>Café del Faro</title>
<style>
body{margin:0;font:18px/1.6 Georgia,serif;background:#12312b;color:#f2f5ef}
main{max-width:980px;margin:auto;padding:72px 32px}
h1{font-size:68px;line-height:1.05;margin:0 0 16px}
ul{list-style:none;padding:0;display:grid;grid-template-columns:1fr 1fr;gap:0 48px;margin-top:40px}
li{display:flex;justify-content:space-between;border-bottom:1px solid #2e5a50;padding:14px 0}
b{color:#f6c453}
</style>
</head>
<body><main>
<h1>Café del Faro</h1>
<p>Tostado cada martes. Abierto de 8:00 a 20:00.</p>
<ul><li>Espresso <b>$1.800</b></li><li>Latte <b>$2.600</b></li><li>Medialuna <b>$1.200</b></li><li>Jugo natural <b>$2.400</b></li></ul>
</main></body>
</html>
`);
const git = (autor, fecha, ...a) => execFileSync('git', ['-c', `user.name=${autor}`, '-c', 'user.email=demo@localhost', '-c', 'core.autocrlf=false', ...a], {cwd: proyecto, stdio: 'ignore', env: {...process.env, GIT_AUTHOR_DATE: fecha, GIT_COMMITTER_DATE: fecha}});
const hace = d => new Date(Date.now() - d * 864e5).toISOString();
git('Ana', hace(9), 'init', '-q'); git('Ana', hace(9), 'add', '-A'); git('Ana', hace(9), 'commit', '-qm', 'Primera caja: total y vuelto');

const modelo = (id, nombre) => `[[modelos]]\nid = "${id}"\nnombre = "${nombre}"\ncomando = ["node", "-e", "console.log('ok')"]\nformato = "texto"\nentrada = "stdin"\npuede_dirigir = true\npuede_editar = true\n`;
const agente = (id, nombre, m, rol) => `[[agentes]]\nid = "${id}"\nnombre = "${nombre}"\nmodelo_id = "${m}"\nrol = "${rol}"\n`;
writeFileSync(join(orq, 'lince.toml'), `[servidor]\npuerto = ${PUERTO}\n[proyecto]\ncarpeta = ${JSON.stringify(proyecto)}\n${modelo('opus', 'Opus 5.5')}${modelo('sonnet', 'Sonnet 5.5')}${modelo('haiku', 'Haiku 5.5')}${modelo('gemini', 'Gemini 4 Neon')}
[director]\nid = "director"\nnombre = "Director"\nmodelo_id = "opus"
${agente('implementador', 'Implementador', 'sonnet', 'escribe el código')}${agente('revisor', 'Revisor', 'gemini', 'revisa cada cambio')}${agente('explorador', 'Explorador', 'haiku', 'lee el proyecto')}`);
[['investigador-web', 'cumplido'], ['pruebas-nocturnas', 'listo'], ['documentador', 'listo'], ['traductor', 'espera']].forEach(([nombre, fase], i) => {
  const id = `x${1700000000 + i}-${i}`;
  writeFileSync(join(sis, `${id}.json`), JSON.stringify({
    id, nombre, modelo: 'sonnet', contrato: {objetivo: ['Buscar novedades del rubro y resumirlas cada semana', 'Correr todas las pruebas de noche e informar lo que falló', 'Mantener la documentación al día con el código', 'Traducir el sitio al inglés y al portugués'][i], carpeta: proyecto, fuera_de_alcance: '', criterio_exito: ''},
    escribe: false, permanente: true, fase, creado: 1, origen: 's0', pos: [[-3100, -60, -1100], [2500, -60, 1800], [900, -60, -3300], [-900, -60, 3600]][i],
    ...(fase === 'cumplido' ? {auto_aprobar: true, cada_horas: 168, proxima: 4102444800, entrega: {resumen: '# Novedades de la semana\n\n1. Tres proveedores nuevos de café de especialidad.', archivos: [], evidencia: ''}} : {}),
    ...(fase === 'espera' ? {entrega: {resumen: '# Sitio traducido\n\nInglés y portugués, listos para revisar.', archivos: [], evidencia: ''}} : {}),
    equipo: ['buscador', 'revisor'].map(n => ({id: n, nombre: n, rol: 'x', modelo: 'haiku', escribe: false, mcp: []})), equipo_fijo: true,
  }));
});

const srv = spawn(exe, ['--sin-ventana'], {cwd: orq, env: {...process.env, USERPROFILE: join(tmp, 'casa'), LOCALAPPDATA: join(tmp, 'local'), NO_UPDATE_NOTIFIER: '1'}, stdio: 'ignore'});
let nav, codigo = 1;
try {
  for (const t0 = Date.now(); Date.now() - t0 < 30000;) { if (await fetch(URL_).then(r => r.ok, () => false)) break; await dormir(300); }
  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=d3d11', '--enable-gpu', '--ignore-gpu-blocklist']});
  const ctx = await nav.newContext({viewport: {width: 1600, height: 900}, deviceScaleFactor: 1.25});
  await ctx.addInitScript(() => localStorage.setItem('lince.sin-aviso-carpeta', 'true'));
  const pag = await ctx.newPage();
  const errores = []; pag.on('pageerror', e => errores.push(e.message)); pag.on('dialog', d => d.accept());
  await pag.goto(URL_);
  await pag.waitForFunction(() => window.__lince?.M.ok && window.__lince.activa?.S.cargado && window.__lince.M.hijos?.ids().length === 4, null, {timeout: 60000});
  await pag.keyboard.press('Escape'); await dormir(2500);
  const foto = async n => { await pag.evaluate(() => { document.getElementById('toast').hidden = true; }); await pag.screenshot({path: join(salida, `${n}.png`)}); console.log('foto', n); };
  const ev = lista => pag.evaluate(l => { const L = window.__lince; for (const e of l) L.procesar(L.activa, {...e, ts: Date.now(), sesion: L.activa.id}); }, lista);
  const modulo = (m, ms = 2500) => pag.evaluate(m => window.__lince.mostrarModulo(m), m).then(() => dormir(ms));
  const proyectoTab = async () => { await pag.locator('#tabs .tab').first().click(); await dormir(600); };
  const abrir = async (ruta, linea) => { await pag.evaluate(([r, l]) => window.__lince.EDITOR.abrirArchivo(r, l), [ruta, linea]); await pag.waitForFunction(n => document.querySelector('#tabs-doc .tab.doc[aria-selected="true"] .nom')?.textContent === n, ruta.split('/').pop(), {timeout: 60000}); await dormir(1500); };
  const conEditor = (f, a) => pag.evaluate(`(${f})(window.monaco.editor.getEditors().find(e => e.getContainerDomNode().classList.contains('doc-ed')), ${JSON.stringify(a ?? null)})`);
  const boton = t => pag.locator('.doc-barra button', {hasText: t}).first().click();

  // La orden que cambió la caja: el antes y el después quedan como puntos de restauración, igual que en un turno real.
  const sid = await pag.evaluate(() => window.__lince.activa.id);
  const antes = execFileSync('git', ['rev-parse', 'HEAD'], {cwd: proyecto}).toString().trim();
  en('src/caja.js', caja2); git('Implementador', hace(0.1), 'commit', '-qam', 'Descuento para socios y errores claros');
  for (const [r, h] of [['checkpoints', antes], ['despues', 'HEAD']]) git('Ana', hace(0), 'update-ref', `refs/lince/${r}/${sid}/7`, h);
  await modulo('chat', 500);
  await ev([
    {t: 'chat', n: 1, de: 'usuario', texto: 'Agrega un descuento del 10 % para socios y revisa que el vuelto siga cuadrando.'},
    {t: 'orden', n: 2, orden_id: 1, de: 'director', para: 'implementador', texto: 'Agrega el descuento de socios en src/caja.js, con su test.'},
    {t: 'herramienta', n: 3, orden_id: 1, de: 'implementador', nombre: 'Edit', detalle: 'src/caja.js'},
    {t: 'resultado', n: 4, orden_id: 1, de: 'implementador', ok: true, escribe: true, resumen: 'Descuento listo', texto: 'Descuento listo: 4 tests en verde.', cambios: {n: 7, archivos: [{estado: 'M', ruta: 'src/caja.js', mas: 14, menos: 6}], mas: 14, menos: 6}},
    {t: 'estado', n: 5, agente: 'revisor', estado: 'trabajando'}, {t: 'estado', n: 6, agente: 'explorador', estado: 'trabajando'},
    {t: 'orden', n: 7, orden_id: 2, de: 'director', para: 'revisor', texto: 'Revisa el redondeo del descuento en src/caja.js.'},
    {t: 'orden', n: 8, orden_id: 3, de: 'director', para: 'explorador', texto: 'Busca dónde más se usa total().'},
    {t: 'chat_delta', texto: 'El descuento ya está en `src/caja.js`. El Revisor está mirando el redondeo.'},
  ]);
  await modulo('arch', 14000); await foto('observatorio-v2');
  await modulo('agentes', 4000); await foto('sistemas');
  await modulo('sis', 6000); await foto('monitor');

  await pag.setViewportSize({width: 1280, height: 720}); // el editor, con la letra más grande
  await abrir('src/precios.js'); await abrir('docs/plan.md'); await boton('Vista previa'); await dormir(600); await foto('ide-markdown');
  await abrir('src/caja.js', 9); await foto('ide-editor');
  await boton('Autoría'); await dormir(1800); await foto('ide-autoria');
  await conEditor(e => { e.setSelection({startLineNumber: 6, startColumn: 1, endLineNumber: 13, endColumn: 2}); e.focus(); });
  await pag.keyboard.press('Control+i'); await pag.locator('.doc-ia input').fill('Permite un descuento distinto por día de la semana y agrega su test'); await foto('ide-ia');
  await pag.locator('.doc-ia button', {hasText: 'Cancelar'}).click(); await boton('Autoría');
  await pag.evaluate(() => window.__lince.EDITOR.abrirDiff({ruta: 'src/caja.js', ck: 7})); await pag.waitForSelector('.doc-leng:text("orden 7")', {timeout: 15000}); await dormir(1500); await foto('ide-comparar');
  await abrir('informes/ventas.py', 17); await dormir(2500); await conEditor(e => { const [m] = e.getModel().findMatches('totl', false, false, true, null, false); e.setPosition(m.range.getStartPosition()); e.focus(); e.trigger('demo', 'editor.action.showHover', {}); }); await dormir(1200); await foto('ide-python');
  await pag.keyboard.press('Escape');
  await pag.keyboard.press('Control+p'); await pag.locator('.paleta-q').fill('ca'); await dormir(900); await foto('ide-abrir'); await pag.keyboard.press('Escape');
  await pag.keyboard.press('Control+Shift+F'); await pag.locator('.paleta-q').fill('precio'); await dormir(1800); await foto('ide-buscar'); await pag.keyboard.press('Escape');
  await abrir('src/web/index.html', 17); await conEditor(e => { e.setPosition({lineNumber: 19, column: 99}); e.focus(); }); await pag.keyboard.type('\nnav>a*4', {delay: 60}); await dormir(1200); await foto('ide-emmet');
  await pag.keyboard.press('Escape'); await pag.keyboard.press('Control+z'); await pag.keyboard.press('Control+z'); await pag.keyboard.press('Control+z');
  await pag.evaluate(() => window.__lince.EDITOR.abrirWeb('src/web/index.html')); await dormir(2500); await foto('ide-web');
  await pag.locator('#ide-term').click(); await pag.waitForSelector('.doc-term .xterm-screen', {timeout: 15000}); await dormir(3000);
  await pag.keyboard.type('npm test'); await pag.keyboard.press('Enter'); await dormir(6000); await pag.keyboard.type('git --no-pager log --oneline'); await pag.keyboard.press('Enter'); await dormir(1500); await foto('ide-terminal');

  await proyectoTab();
  await pag.locator('#btn-config').click(); await pag.locator('.velo button', {hasText: /^Atajos$/}).first().click(); await pag.waitForSelector('.cfg-atajo'); await dormir(600);
  await pag.locator('.cfg-apartado', {hasText: 'Editor y archivos'}).evaluate(x => x.scrollIntoView({block: 'start'})); await dormir(400); await foto('atajos');
  if (errores.length) console.log('errores de página:', errores.join(' | '));
  codigo = errores.length ? 2 : 0;
} catch (e) { console.error('capturas FALLÓ:', e.message ?? e); }
try { await nav?.close(); } catch { /* ya cerrado */ }
srv.kill(); await dormir(600);
try { rmSync(tmp, {recursive: true, force: true}); } catch { /* temporal */ }
process.exit(codigo);
