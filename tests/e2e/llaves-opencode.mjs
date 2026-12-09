// PRUEBA MANUAL (usa la red y tu NVIDIA_API_KEY real de Windows): cambiar la llave en Lince → el agente de opencode responde
// SIN reiniciar nada. Lince aislado (datos y %LOCALAPPDATA% temporales: no toca tus llaves guardadas).
//   1. con la llave de Windows        → el agente (mistral) contesta OK
//   2. guardamos una llave FALSA      → el agente falla con 401 (la de Lince gana y le llega aunque ya hubiera servicio de opencode)
//   3. borramos la falsa              → vuelve a contestar OK
//   node tests/e2e/llaves-opencode.mjs [agente]      (por defecto mistral: glm piensa ~1 min y agota los 90 s de la prueba; necesita `cargo build --release`)
import {spawn} from 'node:child_process';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = join(raiz, 'target', 'release', 'lince.exe'), agente = process.argv[2] ?? 'mistral', PUERTO = 7997, URL = `http://127.0.0.1:${PUERTO}`;
if (!process.env.NVIDIA_API_KEY) { console.error('falta NVIDIA_API_KEY en el entorno (la variable de usuario de Windows)'); process.exit(1); }
const tmp = mkdtempSync(join(tmpdir(), 'lince-llaves-oc-')), local = join(tmp, 'local'), proyecto = join(tmp, 'proyecto');
mkdirSync(local); mkdirSync(proyecto);
writeFileSync(join(tmp, 'lince.toml'), readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(proyecto)}`));
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});
const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, stdio: 'ignore', env: {...process.env, LOCALAPPDATA: local}});
const dormir = ms => new Promise(r => setTimeout(r, ms));
let codigo = 1;
try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aún no */ } await dormir(200); }
  const probar = async () => { const t0 = Date.now(); const r = await (await fetch(`${URL}/api/config/agentes/${agente}/probar`, {method: 'POST'})).json(); return {...r, s: Math.round((Date.now() - t0) / 1000)}; };
  const dec = r => `${r.ok ? 'OK' : 'FALLÓ'} en ${r.s} s · ${(r.texto || r.motivo || '').replace(/\s+/g, ' ').slice(0, 140)}`;
  const a = await probar(); console.log('1. llave de Windows      →', dec(a));
  await fetch(`${URL}/api/llaves/NVIDIA_API_KEY`, {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify({valor: 'nvapi-FALSA-0123456789012345678901234567890123456789'})});
  const b = await probar(); console.log('2. llave FALSA en Lince  →', dec(b));
  await fetch(`${URL}/api/llaves/NVIDIA_API_KEY`, {method: 'DELETE'});
  const c = await probar(); console.log('3. falsa borrada         →', dec(c));
  codigo = a.ok && !b.ok && c.ok ? 0 : 1;
  console.log(codigo === 0 ? 'bien: el cambio de llave llega al agente sin reiniciar nada' : 'MAL: esperaba OK / FALLO / OK');
} catch (e) { console.error('FALLÓ:', e.message ?? e); }
srv.kill(); await dormir(500); try { rmSync(tmp, {recursive: true, force: true}); } catch { /* temporal */ }
process.exit(codigo);
