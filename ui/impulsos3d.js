/* Impulsos eléctricos (v19.2): chispas que viajan por las aristas que ya se dibujan, de nodo en nodo y en cadena. Un solo
   `Points` con un pool fijo (cabeza + cola corta): no se crea nada por cuadro. */

const COLA = 7, VELOCIDAD = 170, DECAE = .62, MINIMO = .22;

/** `material()` da el mismo material de las estrellas (suma luz sin escribir alfa); `alLlegar(nodo, fuerza)` destella el nodo. */
export function crearImpulsos({THREE, grupo, material, alLlegar, permitida = () => true}) {
  let max = 0, puntos = null, aristas = [], deNodo = new Map(), conSalida = [], vivos = [], libres = [], reloj = 0, deuda = 0;
  const rgb = {};

  function liberar() {
    if (!puntos) return;
    grupo.remove(puntos); puntos.geometry.dispose(); puntos.material.dispose(); puntos = null;
  }
  /** Tamaño del pool (según la calidad). */
  function tamano(n) {
    liberar(); max = n; vivos = []; deuda = 0; libres = Array.from({length: n}, () => ({}));
    const g = new THREE.BufferGeometry();
    for (const [nombre, k] of [['position', 3], ['aColor', 3], ['aSize', 1], ['aAlpha', 1], ['aPulso', 1]]) {
      const a = new THREE.BufferAttribute(new Float32Array(n * COLA * k), k); a.setUsage(THREE.DynamicDrawUsage);
      if (nombre === 'aPulso') a.array.fill(-100);
      g.setAttribute(nombre, a);
    }
    g.setDrawRange(0, 0);
    puntos = new THREE.Points(g, material()); puntos.frustumCulled = false; puntos.visible = false; grupo.add(puntos);
  }
  /** `lista`: {a, b (nodos), A, B (posiciones), M (control de la curva o null), color, capa}. */
  function fijar(lista) {
    aristas = lista; deNodo = new Map(); apagar();
    for (const e of lista) {
      e.largo = Math.hypot(e.B[0] - e.A[0], e.B[1] - e.A[1], e.B[2] - e.A[2]) || 1;
      for (const n of [e.a, e.b]) { if (!deNodo.has(n)) deNodo.set(n, []); deNodo.get(n).push(e); }
    }
    conSalida = [...deNodo.keys()];
  }
  /** Hasta `cuantos` impulsos desde `nodo` por aristas distintas (sin volver por `desde`). */
  function lanzar(nodo, fuerza, cuantos, desde = null) {
    const salidas = (deNodo.get(nodo) ?? []).filter(e => e !== desde && permitida(e));
    for (let k = 0; k < cuantos && salidas.length && libres.length; k++) {
      const e = salidas.splice(Math.random() * salidas.length | 0, 1)[0], p = libres.pop();
      p.e = e; p.ida = e.a === nodo; p.t = 0; p.f = fuerza; p.dur = Math.max(.2, Math.min(1, e.largo / VELOCIDAD));
      vivos.push(p);
    }
  }
  function punto(e, t, out, i) {
    const {A, B, M} = e, u = 1 - t;
    for (let k = 0; k < 3; k++) out[i + k] = M ? u * u * A[k] + 2 * u * t * M[k] + t * t * B[k] : u * A[k] + t * B[k];
  }
  function apagar() {
    libres.push(...vivos); vivos = []; deuda = 0;
    if (puntos) { puntos.geometry.setDrawRange(0, 0); puntos.visible = false; }
  }
  /** `ambiente`: chispas sueltas en reposo. `tiempo` es el reloj de las estrellas (para su destello). */
  function cuadro(tiempo, ambiente) {
    if (!puntos) return;
    const ahora = performance.now() / 1000, dt = Math.min(.1, reloj ? ahora - reloj : 0);
    reloj = ahora;
    puntos.material.uniforms.uTime.value = tiempo;
    if (ambiente && conSalida.length) { // actividad tenue: cadenas nuevas por segundo según el pool, sin saturar un grafo chico
      for (deuda += dt * Math.min(max / 8, aristas.length / 10 + .5); deuda >= 1; deuda--) if (vivos.length < max * .6) lanzar(conSalida[Math.random() * conSalida.length | 0], .55 + Math.random() * .3, 1);
    }
    const llegadas = [];
    for (let i = vivos.length - 1; i >= 0; i--) {
      const p = vivos[i];
      p.t += dt / p.dur;
      if (p.t < 1) continue;
      vivos[i] = vivos[vivos.length - 1]; vivos.pop(); libres.push(p);
      llegadas.push([p.ida ? p.e.b : p.e.a, p.f, p.e]);
    }
    for (const [nodo, f, e] of llegadas) {
      alLlegar(nodo, f);
      if (f * DECAE > MINIMO) lanzar(nodo, f * DECAE, Math.random() < .45 ? 2 : 1, e);
    }
    const g = puntos.geometry, P = g.attributes.position.array, C = g.attributes.aColor.array, S = g.attributes.aSize.array, L = g.attributes.aAlpha.array;
    vivos.forEach((p, i) => {
      const {e} = p, cola = Math.min(.1, 6 / e.largo);
      e.color.getRGB(rgb, THREE.SRGBColorSpace);
      for (let j = 0; j < COLA; j++) {
        const v = i * COLA + j, t = Math.max(0, p.t - j * cola), claro = j ? 0 : .6;
        punto(e, p.ida ? t : 1 - t, P, 3 * v);
        C[3 * v] = rgb.r + (1 - rgb.r) * claro; C[3 * v + 1] = rgb.g + (1 - rgb.g) * claro; C[3 * v + 2] = rgb.b + (1 - rgb.b) * claro;
        S[v] = (j ? 14 - 1.7 * j : 20) * (.6 + .4 * p.f);
        L[v] = Math.min(1, .55 + p.f) * (1 - j / COLA) ** 1.2;
      }
    });
    g.setDrawRange(0, vivos.length * COLA);
    puntos.visible = vivos.length > 0;
    for (const nombre of ['position', 'aColor', 'aSize', 'aAlpha']) g.attributes[nombre].needsUpdate = true;
  }
  return {
    tamano, fijar, lanzar, cuadro, apagar, liberar,
    activos: () => vivos.length,
    maximo: () => max,
    aristas: () => aristas.length,
    /** Resolución nueva (cambió la calidad). */
    resolucion(pix) { if (puntos) puntos.material.uniforms.uPix.value = pix; },
  };
}
