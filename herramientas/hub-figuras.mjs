// Genera src/bin/lince-ver/figuras.json desde ui/hub.js: el servidor (lince-ver /hub) dibuja los mismos personajes.
// Uso: node herramientas/hub-figuras.mjs   (hub.test.mjs avisa si quedó desactualizado)
import {writeFileSync} from 'node:fs';
import {figuras} from '../ui/hub.js';
writeFileSync(new URL('../src/bin/lince-ver/figuras.json', import.meta.url), JSON.stringify(figuras()) + '\n');