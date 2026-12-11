// Pruebas de las funciones puras de los visuales v30 (sin DOM ni THREE).
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {palabrasDe, tinteHora, lineasDe, categoriaHerramienta} from './visuales.js';

test('palabrasDe quita markdown, lo vacío y lo corto; recorta lo largo y toma hasta 8', () => {
  assert.deepEqual(palabrasDe('**Hola** `fn` a # -- mundo'), ['Hola', 'fn', 'mundo']);
  assert.equal(palabrasDe('x'.repeat(40))[0].length, 22);
  assert.equal(palabrasDe('uno dos tres cuatro cinco seis siete ocho nueve diez').length, 8);
  assert.deepEqual(palabrasDe(null), []);
});

test('tinteHora: neutro de día, índigo de madrugada, cálido al atardecer y continuo en medianoche', () => {
  assert.deepEqual(tinteHora(12), [1, 1, 1]);
  const m = tinteHora(5), a = tinteHora(19.5);
  assert.ok(m[2] > m[0], 'madrugada más azul');
  assert.ok(a[0] > a[2], 'atardecer más cálido');
  assert.deepEqual(tinteHora(0), tinteHora(24));
  for (let h = 0; h < 24; h += .5) for (const v of tinteHora(h)) assert.ok(v > .85 && v < 1.15, 'siempre tenue');
});

test('lineasDe: tres primeras líneas con texto, sin marcas', () => {
  assert.deepEqual(lineasDe('# Título\n\n- uno\n**dos**\ntres\ncuatro'), ['Título', '- uno', 'dos']);
  assert.equal(lineasDe('a'.repeat(200))[0].length, 90);
});

test('categoriaHerramienta da el tipo de cada herramienta (MCP antes que el verbo)', () => {
  const c = n => categoriaHerramienta(n).id;
  assert.deepEqual(['Read', 'Grep', 'Glob', 'Edit', 'MultiEdit', 'Write', 'Bash', 'PowerShell', 'WebFetch', 'WebSearch', 'mcp__obsidian__obsidian_edit_note', 'TodoWrite', 'Rara', undefined].map(c),
    ['leer', 'leer', 'leer', 'editar', 'editar', 'editar', 'ejecutar', 'ejecutar', 'web', 'web', 'mcp', 'otra', 'otra', 'otra']);
});
