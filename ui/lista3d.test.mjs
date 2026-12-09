// Pruebas de la lista accesible de notas: filtrado y orden, puros y sin DOM.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {abrirLista, filtrarYOrdenar} from './lista3d.js';

const notas = [
  {nodo: 3, ruta: 'Gastro\\Recetas\\Sopa.md', titulo: 'Sopa de invierno', proyecto: 'Gastro', mtime: 1_700_000_000, enlaces: ['Arroz', 'Caldo']},
  {nodo: 1, ruta: 'Gastro\\Recetas\\Arroz.md', titulo: 'Arroz con leche', proyecto: 'Gastro', mtime: 1_750_000_000, enlaces: ['Leche']},
  {nodo: 9, ruta: 'Operaciones\\Caja\\Cierre.md', titulo: 'Cierre de caja', proyecto: 'Operaciones', mtime: 1_650_000_000, enlaces: []},
  {nodo: 4, ruta: 'Salud\\Sueño.md', titulo: 'Higiene del sueño', proyecto: 'Salud', mtime: 1_800_000_000, enlaces: ['Rutina', 'Pantallas', 'Cafeína']},
];
const rutas = l => l.map(n => n.ruta);
const titulos = l => l.map(n => n.titulo);

test('filtrarYOrdenar filtra por título, ruta o proyecto sin tildes ni mayúsculas', () => {
  assert.deepEqual(rutas(filtrarYOrdenar(notas, 'SUENO')), ['Salud\\Sueño.md'], 'tilde y mayúsculas sobran');
  assert.deepEqual(rutas(filtrarYOrdenar(notas, 'sueño')), ['Salud\\Sueño.md']);
  assert.deepEqual(rutas(filtrarYOrdenar(notas, 'operaciones')), ['Operaciones\\Caja\\Cierre.md'], 'busca en el proyecto');
  assert.deepEqual(rutas(filtrarYOrdenar(notas, 'caja')), ['Operaciones\\Caja\\Cierre.md'], 'busca en la ruta');
  assert.deepEqual(rutas(filtrarYOrdenar(notas, 'recetas arroz')), ['Gastro\\Recetas\\Arroz.md'], 'todas las palabras deben aparecer');
  assert.deepEqual(rutas(filtrarYOrdenar(notas, 'gastro leche')), ['Gastro\\Recetas\\Arroz.md'], 'palabras de campos distintos suman');
  assert.deepEqual(rutas(filtrarYOrdenar(notas, 'gastro arroz')), ['Gastro\\Recetas\\Arroz.md']);
  assert.deepEqual(rutas(filtrarYOrdenar(notas, 'no existe')), []);
});

test('ordena por cada columna, ascendente y descendente', () => {
  const porTitulo = ['Arroz con leche', 'Cierre de caja', 'Higiene del sueño', 'Sopa de invierno'];
  assert.deepEqual(titulos(filtrarYOrdenar(notas, '', 'titulo', true)), porTitulo);
  assert.deepEqual(titulos(filtrarYOrdenar(notas, '', 'titulo', false)), porTitulo.slice().reverse());

  assert.deepEqual(titulos(filtrarYOrdenar(notas, '', 'carpeta', true)), ['Arroz con leche', 'Sopa de invierno', 'Cierre de caja', 'Higiene del sueño']);
  assert.deepEqual(titulos(filtrarYOrdenar(notas, '', 'ruta', true)), titulos(filtrarYOrdenar(notas, '', 'carpeta', true)), '«ruta» es alias de «carpeta»');

  assert.deepEqual(titulos(filtrarYOrdenar(notas, '', 'modificada', true)), ['Cierre de caja', 'Sopa de invierno', 'Arroz con leche', 'Higiene del sueño']);
  assert.deepEqual(titulos(filtrarYOrdenar(notas, '', 'mtime', false)), ['Higiene del sueño', 'Arroz con leche', 'Sopa de invierno', 'Cierre de caja'], '«mtime» es alias de «modificada»');

  assert.deepEqual(titulos(filtrarYOrdenar(notas, '', 'enlaces', true)), ['Cierre de caja', 'Arroz con leche', 'Sopa de invierno', 'Higiene del sueño']);
  assert.deepEqual(titulos(filtrarYOrdenar(notas, '', 'enlaces', false)), ['Higiene del sueño', 'Sopa de invierno', 'Arroz con leche', 'Cierre de caja']);
});

test('no muta la entrada y desempata por ruta sin invertir el desempate', () => {
  const copia = rutas(notas);
  filtrarYOrdenar(notas, '', 'modificada', false);
  assert.deepEqual(rutas(notas), copia, 'el arreglo original queda intacto');

  const empate = [
    {titulo: 'Igual', ruta: 'Zeta\\Igual.md', proyecto: 'Z', mtime: 2, enlaces: 0},
    {titulo: 'Igual', ruta: 'Alfa\\Igual.md', proyecto: 'A', mtime: 1, enlaces: 0},
  ];
  const asc = ['Alfa\\Igual.md', 'Zeta\\Igual.md'];
  assert.deepEqual(rutas(filtrarYOrdenar(empate, '', 'titulo', true)), asc);
  assert.deepEqual(rutas(filtrarYOrdenar(empate, '', 'titulo', false)), asc, 'igual título: manda la ruta ascendente');
});

test('casos borde: sin notas, texto en blanco y columna desconocida', () => {
  assert.deepEqual(filtrarYOrdenar(null, '', 'titulo', true), []);
  assert.deepEqual(filtrarYOrdenar(undefined, 'x'), []);
  assert.deepEqual(filtrarYOrdenar([], 'x'), []);
  assert.equal(filtrarYOrdenar(notas, '   ').length, notas.length, 'espacios no filtran');
  assert.deepEqual(titulos(filtrarYOrdenar(notas, '', 'no-existe', true)), titulos(filtrarYOrdenar(notas, '', 'titulo', true)));
});

test('abrirLista se exporta y el módulo respeta la CSP (sin estilos inline ni innerHTML)', () => {
  assert.equal(typeof abrirLista, 'function');
  const fuente = readFileSync(new URL('./lista3d.js', import.meta.url), 'utf8');
  assert.ok(!/\bstyle\s*=/.test(fuente), 'sin atributos style=');
  assert.ok(!/\.style\b/.test(fuente), 'sin element.style');
  assert.ok(!/innerHTML/.test(fuente), 'sin innerHTML');
  assert.ok(/role: 'dialog'/.test(fuente), 'la lista es un dialog');
});
