// node --test ui/hub.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {crearMotor, tipoDe, figuras, W, H, WV} from './hub.js';

const equipo = n => [{id: 'dir', nombre: 'Director', modelo: 'claude-opus-5-5'},
  ...Array.from({length: n}, (_, i) => ({id: 'a' + i, nombre: 'Agente' + i, modelo: ['haiku', 'deepseek-v4', 'gemini-4', 'qwen3', 'mistral', 'llama-4', 'nemotron', 'gpt-x', 'sonnet'][i % 9]}))];
const texto = g => g.map(r => r.map(c => c[0]).join(''));

test('cada modelo tiene su personaje', () => {
  assert.equal(tipoDe({modelo: 'claude-haiku-5-5'}), 'haiku');
  assert.equal(tipoDe({modelo: 'claude-sonnet-5-5'}), 'sonnet');
  assert.equal(tipoDe({modelo: 'gemini-4-hydrogen-high'}), 'hydrogen');
  assert.equal(tipoDe({modelo: 'deepseek-v4.1-flash'}), 'deepseek');
  assert.equal(tipoDe({modelo: 'devstral-2'}), 'mistral');
  assert.equal(tipoDe({modelo: 'gpt-6'}), 'generico');
  assert.equal(tipoDe(null), 'generico');
});

test('con 0 a 8 subagentes el cuadro mide siempre 100×36', () => {
  for (let n = 0; n <= 8; n++) {
    const m = crearMotor(); m.equipo(equipo(n), 'dir', 'mi sesión');
    for (let i = 0; i < n; i++) m.evento({t: 'estado', agente: 'a' + i, estado: i % 2 ? 'trabajando' : 'inactivo'}, true);
    m.evento({t: 'orden', de: 'dir', para: 'a0', texto: 'lee el código'}, true);
    m.evento({t: 'estado', agente: 'a1', estado: 'necesita_ayuda'}, true);
    for (let t = 0; t < 120; t++) {
      m.tick(); const g = m.cuadro();
      assert.equal(g.length, H);
      for (const fila of g) { assert.equal(fila.length, W); for (const c of fila) assert.equal([...c[0]].length, 1); }
    }
  }
});

test('una orden viaja del director al agente y el agente destella al llegar', () => {
  const m = crearMotor(); m.equipo(equipo(3), 'dir');
  m.evento({t: 'orden', de: 'dir', para: 'a0', texto: 'revisa movil.js'}, true);
  let vio = false;
  for (let t = 0; t < 80; t++) { m.tick(); if (texto(m.cuadro()).some(f => f.includes('●'))) vio = true; }
  assert.ok(vio, 'el paquete no apareció');
  assert.ok(texto(m.cuadro())[33].startsWith('› director → agente0: revisa movil.js'));
});

test('lo que viene del historial no lanza paquetes', () => {
  const m = crearMotor(); m.equipo(equipo(1), 'dir');
  m.evento({t: 'orden', de: 'dir', para: 'a0', texto: 'x'}, false);
  m.tick();
  assert.ok(!texto(m.cuadro()).slice(1, 33).some(f => /[01]●|●[01]/.test(f)));
});

test('un texto de agente con códigos de control no rompe la fila', () => {
  const m = crearMotor(); m.equipo(equipo(2), 'dir');
  m.evento({t: 'herramienta', agente: 'a0', nombre: 'Bash', detalle: 'echo \u001b[31mrojo\n\tx'}, true);
  m.tick(); for (const f of m.cuadro()) assert.equal(f.length, W);
});

test('los personajes de lince-ver están al día con hub.js', () => {
  const guardado = readFileSync(new URL('../src/bin/lince-ver/figuras.json', import.meta.url), 'utf8');
  assert.equal(guardado, JSON.stringify(figuras()) + '\n', 'corre: node herramientas/hub-figuras.mjs');
});
test('el clic sabe qué caja es de quién (sin cruzarse y dentro del cuadro)', () => {
  for (const n of [0, 3, 6, 8]) {
    const m = crearMotor(); m.equipo(equipo(n), 'dir'); m.cuadro();
    assert.equal(m.zonas.length, n + 1);
    assert.ok(m.zonas.some(z => z.id === 'dir'));
    for (const z of m.zonas) assert.ok(z.x >= 0 && z.y >= 0 && z.x + z.w <= W && z.y + z.h <= H, JSON.stringify(z));
    for (const a of m.zonas) for (const b of m.zonas) if (a !== b)
      assert.ok(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y, `${a.id} pisa a ${b.id}`);
  }
});
test('de pie: 49 columnas, nada se sale y las cajas no se pisan (0 a 16 agentes)', () => {
  for (let n = 0; n <= 16; n++) {
    const m = crearMotor(); m.equipo(equipo(n), 'dir'); m.evento({t: 'estado', agente: 'a0', estado: 'necesita_ayuda'}, true);
    for (let k = 0; k < 30; k++) m.tick();
    const g = m.cuadro(true), filas = Math.max(1, Math.ceil(n / 2));
    assert.equal(g.length, 14 + filas * 10);
    for (const r of g) assert.equal(r.length, WV);
    for (const z of m.zonas) assert.ok(z.x >= 0 && z.x + z.w <= WV && z.y + z.h <= g.length, JSON.stringify(z));
    for (const a of m.zonas) for (const b of m.zonas) if (a !== b)
      assert.ok(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y, `${a.id} pisa a ${b.id}`);
  }
});test('apaisado con más de 8: todos en filas de 4, sin pisarse ni salirse', () => {
  for (const n of [9, 13, 16]) {
    const m = crearMotor(); m.equipo(equipo(n), 'dir'); m.evento({t: 'estado', agente: 'a0', estado: 'necesita_ayuda'}, true);
    for (let k = 0; k < 30; k++) m.tick();
    const g = m.cuadro();
    assert.equal(m.zonas.length, n + 1);
    assert.equal(g.length, 15 + Math.ceil(n / 4) * 10);
    for (const r of g) assert.equal(r.length, W);
    for (const z of m.zonas) assert.ok(z.x >= 0 && z.x + z.w <= W && z.y + z.h <= g.length, JSON.stringify(z));
    for (const a of m.zonas) for (const b of m.zonas) if (a !== b)
      assert.ok(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y, `${a.id} pisa a ${b.id}`);
  }
});