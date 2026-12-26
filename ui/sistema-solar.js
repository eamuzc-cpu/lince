/* Un sistema solar de la escena de Órbitas (v26): el del Director principal y el de cada director hijo se dibujan con esto,
   así tienen la misma calidad. Lo global de la escena (fondo, rejilla, mira, motas, luces) lo pone quien llama. */

/**
 * @param ctx  {THREE, CSS2DObject, camera, h, M, halo(color, escala, op), aroTex, mota(x,y,z,vx,vy,vz,color,vida), reducir(), D_REF,
 *              pieles?() → el módulo de planetas3d.js si el aspecto «planetas» está activo, o null; cerebros?() → [{nombre, color}]}
 * @param opc  {padre, centro, id, color, agentes: [{id, color, critico}], etiqueta(a, esDir) → button, radios: {r0, paso, rc, pc, planeta}}
 */
import {crearSondas} from '/sonda.js';
let sondas = null; // las geometrías de la sonda, una sola vez para toda la escena

export function crearSistemaSolar(ctx, opc) {
  const {THREE, CSS2DObject, camera, h, M, halo, aroTex, mota, reducir} = ctx;
  const sobrio = () => reducir() || M.nivel?.() === 1; // gráficos bajos: sin adornos (ondas, chispas, gravedad); lo que informa se queda
  const colores = {ambar: new THREE.Color('#E59A38'), cian: new THREE.Color('#4CC9B0'), berm: new THREE.Color('#D9534F'), linea: new THREE.Color(0x3a474b)};
  const v1 = new THREE.Vector3(), v2 = new THREE.Vector3(), v3 = new THREE.Vector3(), cero = new THREE.Vector3(), cTmp = new THREE.Color();
  const EJE_Z = new THREE.Vector3(0, 0, 1);
  const grupo = new THREE.Group(); grupo.position.copy(opc.centro); opc.padre.add(grupo);
  const centro = grupo.position, camAros = new THREE.Vector3(1e9, 0, 0);

  // núcleo del director
  const nucleo = new THREE.Group(); grupo.add(nucleo);
  const nucleoMesh = new THREE.Mesh(new THREE.SphereGeometry(20, 48, 32), new THREE.MeshBasicMaterial({color: opc.color}));
  const brillo = new THREE.Mesh(new THREE.SphereGeometry(13, 32, 24), new THREE.MeshBasicMaterial({color: opc.brillo ?? 0xffe0a8}));
  const jaula1 = new THREE.Mesh(new THREE.IcosahedronGeometry(32, 1), new THREE.MeshBasicMaterial({color: opc.color, wireframe: true, transparent: true, opacity: .35}));
  const jaula2 = new THREE.Mesh(new THREE.IcosahedronGeometry(42, 1), new THREE.MeshBasicMaterial({color: opc.color, wireframe: true, transparent: true, opacity: .15}));
  const haloN = halo(opc.color, 170, .85);
  nucleo.add(nucleoMesh, brillo, jaula1, jaula2, haloN);
  const N = {mesh: nucleoMesh, id: opc.id, jaulas: [jaula1, jaula2], halo: haloN, brillo, pulso: -9};

  // Aro que mira a la cámara (v25): el cronómetro de un planeta frenado. El anillo de cuota del director se quitó a pedido.
  const arco = (r, grosor, fr) => new THREE.RingGeometry(r, r + grosor, 96, 1, Math.PI / 2, Math.max(.001, fr) * Math.PI * 2);
  const plano = color => new THREE.MeshBasicMaterial({color, transparent: true, opacity: .9, side: THREE.DoubleSide, depthWrite: false});
  function soltarEclipse(nd) {
    if (!nd.ecl) return;
    for (const m of [nd.ecl.sombra, nd.ecl.aro]) { m.geometry.dispose(); m.material.dispose(); m.removeFromParent(); }
    nd.ecl = null;
  }
  /** Sombra parcial sobre el planeta y un aro que se acorta hasta que el modelo vuelve. `ec`: {resta: 0..1} o null. */
  function eclipsar(nd, ec) {
    if (!ec) return soltarEclipse(nd);
    if (!nd.ecl) {
      const sombra = new THREE.Mesh(new THREE.CircleGeometry(nd.radio, 48), new THREE.MeshBasicMaterial({color: 0x07090a, transparent: true, opacity: .86, depthWrite: false}));
      const aro = new THREE.Mesh(arco(nd.radio + 4, 1.3, ec.resta), plano(colores.ambar));
      grupo.add(sombra, aro); nd.ecl = {sombra, aro, q: ec.resta};
    }
    const q = Math.round(ec.resta * 100) / 100;
    if (q !== nd.ecl.q) { nd.ecl.q = q; nd.ecl.aro.geometry.dispose(); nd.ecl.aro.geometry = arco(nd.radio + 4, 1.3, q); }
    nd.mesh.getWorldPosition(v1).sub(centro);
    v2.set(.6, .25, 0).applyQuaternion(camera.quaternion).multiplyScalar(nd.radio);
    v3.copy(camera.position).sub(centro).sub(v1).setLength(nd.radio * 1.1);
    nd.ecl.sombra.position.copy(v1).add(v2).add(v3);
    nd.ecl.aro.position.copy(v1);
    nd.ecl.sombra.quaternion.copy(camera.quaternion); nd.ecl.aro.quaternion.copy(camera.quaternion);
  }

  // CSS2DRenderer pisa el transform de su elemento: la escala por distancia va en el botón, dentro de este contenedor
  const rotulo = b => new CSS2DObject(h('div', {class: 'nodo3d-r'}, b));
  // escala por distancia: no crece al acercarse (s=1) y se achica hasta 45 % al alejarse; cuadros sin cambio no tocan el DOM
  const ESC_MIN = opc.escMin ?? .45; // los hijos, más legibles desde lejos
  const escalar = (o, d) => {
    const s = Math.round(Math.min(1, Math.max(ESC_MIN, ctx.D_REF / d)) * 100) / 100;
    if (s === o.esc) return; o.esc = s;
    o.label.style.scale = s; o.label.style.setProperty('--o', (.55 + .45 * s).toFixed(2));
    o.label.classList.toggle('lejos', s < .6);
  };
  // la etiqueta del director va ENCIMA del núcleo: así no choca con las de los nodos que pasan por delante
  const eDir = opc.etiqueta(null, true), lab0 = rotulo(eDir); lab0.position.set(0, 52, 0); lab0.center.set(.5, 1); nucleo.add(lab0);
  N.label = eDir;

  // órbitas inclinadas
  const nodos = new Map();
  const TILT = [.38, -.62, .95, -.25, .7], TWIST = [.2, -.5, .6, -.1, .35], PERIODO = [64, 78, 90, 70, 82];
  const colocar = (lista, r0, paso, tilts, esCrit) => lista.forEach((a, i) => orbe(a, i, lista.length, r0, paso, tilts, esCrit));
  /** Aro de órbita con profundidad (v27): una cinta fina que se afina y se apaga con la distancia a la cámara
   *  (cerca marcada, lejos fina y tenue). Es un Mesh con el mismo material que antes (color, opacidad, escala). */
  const NSEG = 120, LADOS = 3, W_CERCA = 1.2, W_LEJOS = .3, A_LEJOS = .22;
  const cosq = Float32Array.from({length: NSEG}, (_, i) => Math.cos(i / NSEG * 6.2832)), sinq = Float32Array.from({length: NSEG}, (_, i) => Math.sin(i / NSEG * 6.2832));
  function crearAro(r, color, o) {
    const pos = new Float32Array(NSEG * LADOS * 3), col = new Float32Array(NSEG * LADOS * 4).fill(1), idx = [];
    for (let i = 0; i < NSEG; i++) for (let j = 0; j < LADOS; j++) {
      const a = i * LADOS + j, b = ((i + 1) % NSEG) * LADOS + j, c = ((i + 1) % NSEG) * LADOS + (j + 1) % LADOS, d = i * LADOS + (j + 1) % LADOS;
      idx.push(a, b, d, b, c, d);
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.BufferAttribute(pos, 3).setUsage(THREE.DynamicDrawUsage));
    g.setAttribute('color', new THREE.BufferAttribute(col, 4).setUsage(THREE.DynamicDrawUsage)); g.setIndex(idx);
    const m = new THREE.Mesh(g, new THREE.MeshBasicMaterial({color, vertexColors: true, transparent: true, opacity: o, side: THREE.DoubleSide, depthWrite: false}));
    m.material.forceSinglePass = true; // una sola llamada de dibujo por órbita aunque sea transparente y de dos caras
    m.userData.o = o; m.userData.r = r;
    forma(m, null, 0, 0); // de partida: ancho y tenuidad medios (igual que las líneas de antes)
    g.computeBoundingSphere(); // fuera de cámara no se dibuja (el ancho cambia unas décimas: cabe de sobra)
    return m;
  }
  /** Reescribe ancho y transparencia de cada tramo. `orbita`: el grupo inclinado; `dSis`: distancia de la cámara al centro del sistema. */
  function forma(m, orbita, dSis, forzar) {
    const r = m.userData.r, pos = m.geometry.attributes.position.array, col = m.geometry.attributes.color.array;
    if (orbita) orbita.updateWorldMatrix(true, false);
    for (let i = 0; i < NSEG; i++) {
      let t = .5;
      if (orbita) { v1.set(cosq[i] * r, 0, sinq[i] * r).applyMatrix4(orbita.matrixWorld); t = Math.min(1, Math.max(0, (camera.position.distanceTo(v1) - (dSis - r)) / (2 * r))); }
      const w = W_CERCA + (W_LEJOS - W_CERCA) * t, al = 1 + (A_LEJOS - 1) * t;
      for (let j = 0; j < LADOS; j++) {
        const f = j / LADOS * 6.2832, k = (i * LADOS + j) * 3, radial = Math.cos(f) * w, alto = Math.sin(f) * w;
        pos[k] = (r + radial) * cosq[i]; pos[k + 1] = alto; pos[k + 2] = (r + radial) * sinq[i];
        col[(i * LADOS + j) * 4 + 3] = al;
      }
    }
    m.geometry.attributes.position.needsUpdate = m.geometry.attributes.color.needsUpdate = true;
  }
  function orbe(a, i, total, r0, paso, tilts, esCrit) {
    const color = a.color, r = r0 + i * paso, k = i % tilts.length;
    const orbita = new THREE.Group();
    orbita.rotation.set(tilts[k], 0, esCrit ? -TWIST[k] : TWIST[k]); grupo.add(orbita);
    const aro = crearAro(r, color, esCrit ? .32 : .4); orbita.add(aro);
    const radio = (esCrit ? 8.5 : 7.5) * (opc.radios?.planeta ?? 1);
    const mat = new THREE.MeshStandardMaterial({color, emissive: color, emissiveIntensity: .2, roughness: .45, metalness: .15, transparent: true});
    // «Pensando»: la superficie ondula (suma de senos = ruido suave) mientras el agente razona sin escribir. uOnda 0 = esfera lisa.
    const uni = {uT: {value: 0}, uOnda: {value: 0}};
    mat.onBeforeCompile = sh => {
      Object.assign(sh.uniforms, uni);
      sh.vertexShader = sh.vertexShader.replace('#include <common>', '#include <common>\nuniform float uT;\nuniform float uOnda;')
        .replace('#include <begin_vertex>', `#include <begin_vertex>
          float rz = sin(position.y * .9 + uT * 3.1) * .5 + sin(position.x * 1.3 - uT * 2.3) * .35 + sin(position.z * 1.1 + uT * 2.7) * .3;
          transformed += normal * uOnda * rz * 1.15;`);
    };
    const mesh = new THREE.Mesh(new THREE.SphereGeometry(radio, 32, 24), mat);
    const th0 = (i / total) * 6.2832 + (esCrit ? .8 : 0);
    orbita.add(mesh);
    const hl = halo(color, radio * 5, .15); mesh.add(hl);
    // Logo del agente (p. ej. Hermes): una silueta oscura y translúcida sobre el orbe, como una sombra.
    let sombra = null;
    if (a.logo) {
      sombra = new THREE.Sprite(new THREE.SpriteMaterial({map: a.logo, color: 0x07090a, transparent: true, opacity: .62, depthTest: false, depthWrite: false}));
      sombra.scale.setScalar(radio * 1.75); sombra.renderOrder = 3; mesh.add(sombra);
    }
    const eNodo = opc.etiqueta(a, false), lab = rotulo(eNodo); lab.position.set(0, -(radio + 4), 0); lab.center.set(.5, 0); mesh.add(lab);
    const linea = new THREE.Line(new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(), new THREE.Vector3()]),
      new THREE.LineBasicMaterial({color: 0x3a474b, transparent: true, opacity: .55}));
    linea.frustumCulled = false; grupo.add(linea);
    const motas = new Float32Array(18 * 3);
    for (let j = 0; j < 18; j++) { const q = j / 18 * 6.2832, rm = radio * (1.9 + (j % 3) * .3); motas.set([Math.cos(q) * rm, ((j % 3) - 1) * radio * .4, Math.sin(q) * rm], j * 3); }
    const motasG = new THREE.BufferGeometry(); motasG.setAttribute('position', new THREE.BufferAttribute(motas, 3));
    const tecleo = new THREE.Points(motasG, new THREE.PointsMaterial({color, size: 2.2, sizeAttenuation: false, transparent: true, opacity: .9, depthWrite: false}));
    tecleo.visible = false; mesh.add(tecleo);
    nodos.set(a.id, {id: a.id, mesh, mat, halo: hl, aro, linea, tecleo, label: eNodo, orbita, r, th0, w: 6.2832 / PERIODO[(i + (esCrit ? 2 : 0)) % PERIODO.length],
      tam: 1, color: new THREE.Color(color), estado: 'inactivo', vuelo: 0, pulso: -9, flash: -9, temblor: -9, tras: false, uni, onda: 0, razona: false, escribio: -9, radio,
      nace: null, nk: 1, cuota: 0, barrido: null, sale: null, lab, sombra, a, piel: null, conPiel: false, act: 0});
  }
  const {r0: R0 = 110, paso: PASO = 52, rc: RC = 305, pc: PC = 26} = opc.radios ?? {}; // el teléfono las junta: su pantalla es angosta
  colocar(opc.agentes.filter(a => !a.critico), R0, PASO, TILT, false);
  colocar(opc.agentes.filter(a => a.critico), RC, PC, [1.15, -.85], true);

  /** Un agente nuevo en un sistema ya dibujado: en la primera órbita libre, naciendo desde el núcleo. */
  function agregar(a) {
    const ocupadas = new Set([...nodos.values()].map(nd => Math.round((nd.r - 110) / 52)));
    let i = 0; while (ocupadas.has(i)) i++;
    orbe(a, i, nodos.size + 1, 110, 52, TILT, false);
    nacer(a.id);
  }
  function soltarOrbe(id) {
    const nd = nodos.get(id); if (!nd) return;
    nd.orbita.traverse(o => { if (o.isCSS2DObject) o.element.remove(); o.geometry?.dispose(); for (const m of [o.material].flat()) m?.dispose(); });
    nd.orbita.removeFromParent();
    soltarEclipse(nd);
    nd.linea.geometry.dispose(); nd.linea.material.dispose(); nd.linea.removeFromParent();
    nodos.delete(id);
  }
  /** Se apaga y sale (con «Reducido», de golpe). */
  const quitar = id => { const nd = nodos.get(id); if (!nd) return; if (reducir()) soltarOrbe(id); else nd.sale = M.t; };
  function recolorear(id, color) {
    const nd = nodos.get(id); if (!nd) return;
    nd.color.set(color); nd.mat.color.set(color); nd.aro.material.color.set(color); nd.tecleo.material.color.set(color);
    nd.label.style.setProperty('--c', color);
  }
  const posMundo = (id, out) => { (id === opc.id ? N.mesh : nodos.get(id)?.mesh)?.getWorldPosition(out); return out; };

  // ---- partículas de orden / resultado ----
  const pulsos = [], ondas = [], etArch = [];
  const soltarPulso = p => {
    p.et?.removeFromParent(); // así CSS2DRenderer quita también su elemento del DOM
    grupo.remove(p.g); p.g.traverse(o => { o.geometry?.dispose(); o.material?.dispose(); });
  };
  /** Anillo que se expande en el orbe que recibe. */
  const onda = (obj, color, tam) => {
    const sp = new THREE.Sprite(new THREE.SpriteMaterial({map: aroTex, color, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending}));
    obj.add(sp); ondas.push({sp, t0: M.t, tam});
  };
  /** Explosión pequeña de chispas del color del agente. */
  const chispas = nd => {
    nd.mesh.getWorldPosition(v1); M.efectos.chispas++;
    for (let i = 0; i < 26; i++) {
      const a = Math.random() * 6.2832, b = Math.acos(2 * Math.random() - 1), v = 55 + Math.random() * 70;
      mota(v1.x, v1.y, v1.z, v * Math.sin(b) * Math.cos(a), v * Math.cos(b), v * Math.sin(b) * Math.sin(a), nd.color, .65 + Math.random() * .4);
    }
  };
  function pulso(id, color, reversa, etiqueta = '', falla = false) {
    const nodo = nodos.get(id); if (!nodo) return;
    if (reducir()) { (reversa && !falla ? N : nodo).pulso = M.t; return; }
    if (reversa) { // la tarea terminó en este orbe: destello y chispas si salió bien; si falló, tiembla y se pone rojo 1 s
      if (falla) { nodo.temblor = M.t; M.efectos.temblor++; } else { nodo.flash = M.t; chispas(nodo); }
    } else M.efectos.estela++;
    // La orden viaja como una sonda (la cabeza) con tres chispas de estela.
    const g = new THREE.Group();
    const cabeza = (sondas ??= crearSondas(THREE)).nueva(color); cabeza.scale.setScalar(2); g.add(cabeza);
    for (let i = 1; i < 4; i++) g.add(new THREE.Mesh(new THREE.SphereGeometry(2.4 - i * .5, 8, 6),
      new THREE.MeshBasicMaterial({color, transparent: true, opacity: 1 - i * .22, blending: THREE.AdditiveBlending, depthWrite: false})));
    const et = etiqueta ? new CSS2DObject(h('div', {class: 'pulso-et', text: etiqueta})) : null;
    if (et) g.children[0].add(et);
    grupo.add(g); pulsos.push({id, g, et, color, falla, t0: M.t, dur: falla ? 1.2 : 1.0, reversa});
  }
  function limpiar() {
    pulsos.forEach(soltarPulso); pulsos.length = 0;
    for (const o of ondas) { o.sp.removeFromParent(); o.sp.material.dispose(); }
    ondas.length = 0;
    nodos.forEach(nd => { nd.flash = nd.temblor = nd.escribio = -9; nd.barrido = null; });
    for (const v of etArch) v.et.removeFromParent();
    etArch.length = 0;
  }
  /** Mensaje enviado al director: una onda grande sale del núcleo (v30). */
  const oir = () => { if (sobrio()) return; N.pulso = M.t; onda(N.mesh, colores.ambar, 110); M.efectos.oir = (M.efectos.oir ?? 0) + 1; };
  const escribe = id => { const nd = nodos.get(id); if (nd && !reducir()) { nd.escribio = M.t; M.efectos.escribe++; } };
  /** Onda de archivo tocado: un anillo sale del orbe y el nombre del archivo se ve un instante. */
  function archivo(id, texto) {
    const nd = nodos.get(id) ?? (id === opc.id ? N : null);
    if (!nd || sobrio()) return;
    M.efectos.ondaArch++;
    onda(nd.mesh, nd.color ?? colores.ambar, 46);
    while (etArch.length >= 4) etArch.shift().et.removeFromParent(); // pocas a la vez: tres agentes editando no tapan el mapa
    const et = new CSS2DObject(h('div', {class: 'arch-et', text: texto}));
    et.position.set(0, (nd.radio ?? 20) + 10, 0); nd.mesh.add(et);
    etArch.push({et, t0: M.t});
  }
  /** Agente nuevo: el orbe nace en el núcleo y sale en espiral a su órbita. */
  const nacer = id => {
    const nd = nodos.get(id); if (!nd || sobrio()) return;
    nd.nace = M.t; M.efectos.nace++;
    // Sale como una chispa del núcleo de SU director (sea el principal o un hijo) y frena hasta su órbita.
    N.pulso = M.t; N.mesh.getWorldPosition(v1);
    for (let i = 0; i < 16; i++) { const a = Math.random() * 6.2832, v = 40 + Math.random() * 60; mota(v1.x, v1.y, v1.z, v * Math.cos(a), (Math.random() - .5) * 30, v * Math.sin(a), nd.color, .5 + Math.random() * .4); }
  };
  /** Cambio de cuenta: el halo del agente recibe un barrido del color de la cuenta vieja al de la nueva. */
  function barrido(id, de, a) {
    const nd = nodos.get(id); if (!nd || sobrio()) return;
    nd.barrido = {t0: M.t, de: new THREE.Color(de), a: new THREE.Color(a)}; M.efectos.barrido++;
    onda(nd.mesh, nd.barrido.a, 40);
  }

  /** Aspecto «planetas» (v32): la piel cuelga del orbe (hereda órbita, nacimiento, pulso y temblor) y la esfera
   *  deja de dibujarse pero sigue ahí para el clic. Se arma la primera vez que hace falta y se esconde al volver a orbes. */
  const solV = new THREE.Vector3();
  let solPiel = null, matNucleo = nucleoMesh.material;
  function vestir(nd, P) {
    const on = !!P;
    if (on && !nd.piel) { nd.piel = P.piel({id: nd.id, color: '#' + nd.color.getHexString(), cerebros: ctx.cerebros?.() ?? []}, {radio: nd.radio, orbita: nd.orbita}); nd.mesh.add(nd.piel.grupo); }
    nd.conPiel = on; nd.cerca = null; // el nivel de detalle se decide en el cuadro
    if (!on) lod(nd, false);
  }
  /** Nivel de detalle (v32): lejos de la cámara (a más de LEJOS) la piel se esconde y vuelve el orbe simple de su color;
   *  a esa distancia el planeta mide pocos píxeles y su detalle no se ve, pero costaría lo mismo dibujarlo. */
  const LEJOS = 1000;
  function lod(nd, cerca) {
    if (nd.cerca === cerca) return; nd.cerca = cerca;
    if (nd.piel) nd.piel.grupo.visible = cerca;
    nd.mat.colorWrite = !cerca; nd.mat.depthWrite = !cerca;
    if (nd.sombra) nd.sombra.visible = !cerca;
    nd.lab.position.y = -((cerca ? nd.radio * 1.45 * 1.2 : nd.radio) + 4);
  }
  function vestirNucleo(P) {
    if (P && !solPiel) solPiel = P.sol();
    nucleoMesh.material = P ? solPiel.mat : matNucleo;
  }
  const cambiarCerebro = (entra, sale) => nodos.get('segundo-cerebro')?.piel?.nd.cambiar?.(entra, sale);

  /** Órbitas, estados, núcleo, pulsos y ondas de un cuadro. `vista`: {vel, foco, cuota(id), atenuado(id), piensa, ancho, alto, detalle} */
  function cuadro(t, dt, vista) {
    const P = ctx.pieles?.() ?? null;
    if ((nucleoMesh.material === solPiel?.mat) !== !!P) vestirNucleo(P);
    if (P) { solPiel.anima(t, vista.piensa ? 1 : 0); grupo.getWorldPosition(solV); }
    nodos.forEach(nd => { // órbitas
      if (!reducir()) nd.th0 += nd.w * dt * vista.vel;
      let rr = nd.r, ang = nd.th0;
      if (nd.nace !== null) { // agente nuevo: nace en el núcleo y sale en espiral hasta su órbita (el aro se abre con él)
        const k = Math.min(1, Math.max(0, (t - nd.nace) / 2.4)), e = 1 - (1 - k) ** 3; // nace en el futuro: espera dentro del núcleo
        rr = nd.r * e; ang = nd.th0 - (1 - e) * 9.4; nd.nk = .15 + .85 * e; nd.aro.scale.setScalar(Math.max(.001, e));
        if (k >= 1) nd.nace = null;
      } else if (nd.nk !== 1) { nd.nk = 1; nd.aro.scale.setScalar(1); }
      // Gravedad por carga (v30): con trabajo se acerca al director (72 % del radio); libre, vuelve despacio a su órbita.
      const meta = nd.estado === 'trabajando' || nd.estado === 'pensando' ? .72 : 1;
      nd.g = sobrio() ? meta : (nd.g ?? 1) + (meta - (nd.g ?? 1)) * Math.min(1, dt * (meta < 1 ? .9 : .35));
      if (Math.abs(nd.g - meta) < .001) nd.g = meta;
      rr *= nd.g; if (nd.nace === null) nd.aro.scale.setScalar(nd.g);
      nd.mesh.position.set(Math.cos(ang) * rr, 0, Math.sin(ang) * rr);
      nd.tb = Math.max(0, 1 - (t - nd.temblor)); // 1 s de temblor tras fallar (el desplazamiento se suma después de fijar la posición)
      if (nd.tb > 0) { nd.mesh.position.x += Math.sin(t * 95) * nd.tb * 2.6; nd.mesh.position.y += Math.cos(t * 80) * nd.tb * 2.6; }
    });
    if (!reducir()) { nucleo.rotation.y += dt * .12 * vista.vel; N.jaulas[1].rotation.x -= dt * .08 * vista.vel; }
    v3.copy(centro).project(camera);
    const pcx = v3.x, pcy = v3.y, dNucleo = camera.position.distanceTo(centro), W = vista.ancho, H = vista.alto;
    nodos.forEach(nd => { // estado → color / pulso / enlace / oclusión de etiqueta
      const e = nd.estado, pop = Math.max(0, 1 - (t - nd.pulso) / .6);
      // Despertar (v27): un agente en reposo que recibe trabajo se enciende del centro hacia afuera antes de acelerar.
      const trab = e === 'pensando' || e === 'trabajando';
      if (trab && !nd.trab && !reducir() && nd.nk === 1) { nd.despierta = t; M.efectos.despierta = (M.efectos.despierta ?? 0) + 1; }
      nd.trab = trab;
      const kd = nd.despierta === undefined ? 1 : Math.min(1, (t - nd.despierta) / .9), ign = reducir() ? 1 : kd * kd * (3 - 2 * kd);
      if (kd >= 1 && nd.despierta !== undefined) { nd.despierta = undefined; onda(nd.mesh, nd.color, 40); }
      let col = nd.color, k = .18, ha = .15;
      if (e === 'pensando' || e === 'trabajando') { k = .9 + (reducir() ? 0 : .45 * Math.sin(t * 6)); ha = .75; }
      else if (e === 'fallo') { col = colores.berm; k = .9; ha = .6; }
      else if (e === 'necesita_ayuda') { col = colores.ambar; k = .2 + (reducir() ? .5 : .9 * (.5 + .5 * Math.sin(t * 8))); ha = .7; }
      else if (e === 'esperando') { col = colores.cian; k = .35 + (reducir() ? .2 : .3 * (.5 + .5 * Math.sin(t * 2.2))); ha = .45; }
      if (nd.apagado) { col = colores.linea; k = .03; ha = 0; }
      const fl = Math.max(0, 1 - (t - nd.flash) / .5); // destello al terminar bien
      if (nd.tb > 0) { col = colores.berm; k = Math.max(k, 1.5 * nd.tb); ha = Math.max(ha, .85 * nd.tb); } // fallo: rojo y tembloroso
      // cuota: el halo se adelgaza según lo usado (con «Reducido» el dato se ve igual, sin deslizarse)
      const uso = vista.cuota(nd.id);
      nd.cuota = reducir() || Math.abs(uso - nd.cuota) < .002 ? uso : nd.cuota + (uso - nd.cuota) * Math.min(1, dt * 2.5);
      nd.halo.scale.setScalar(nd.radio * 5 * (1 - .5 * nd.cuota) * (.3 + .7 * ign)); // (es hijo del orbe: ya hereda su escala de nacimiento)
      let bar = 0; // cambio de cuenta: un barrido de color pasa por el halo
      if (nd.barrido) {
        const kb = (t - nd.barrido.t0) / 1.2;
        if (kb >= 1) nd.barrido = null;
        else { bar = Math.sin(Math.PI * kb); cTmp.copy(nd.barrido.de).lerp(nd.barrido.a, Math.min(1, kb * 1.6)); }
      }
      nd.mat.emissive.copy(col); nd.mat.emissiveIntensity = k * (.3 + .7 * ign) + pop * 1.2 + fl * 2.4;
      nd.mat.opacity = nd.apagado ? .28 : 1; nd.aro.material.opacity = nd.apagado ? .08 : nd.aro.userData.o;
      nd.halo.material.color.copy(col); if (bar) nd.halo.material.color.lerp(cTmp, bar);
      nd.halo.material.opacity = (vista.foco && vista.foco !== nd.id ? .3 : 1) * Math.min(1, ha * (.35 + .65 * ign) * (1 - .35 * nd.cuota) + pop * .5 + fl * .6 + bar * .5) * vista.atenuado(nd.id) * nd.nk;
      // tamaño según el trabajo de hoy (0..1): raíz suave, entre 0,85 y 1,4 veces; cambia despacio
      const trabajo = Math.sqrt(Math.min(1, Math.max(0, vista.trabajo?.(nd.id) ?? 0))), tam = .85 + .55 * trabajo;
      nd.tam = reducir() || Math.abs(tam - nd.tam) < .002 ? tam : nd.tam + (tam - nd.tam) * Math.min(1, dt * .8);
      nd.mesh.scale.setScalar(nd.nk * nd.tam * (1 + (reducir() ? 0 : pop * .35 + fl * .3)));
      if (nd.conPiel !== !!P) vestir(nd, P);
      if (nd.conPiel) { // la piel se anima con el trabajo; lejos de la cámara o en gráficos bajos se queda quieta (ahorra cuadros)
        nd.act += ((trab ? 1 : 0) - nd.act) * Math.min(1, dt * 2.5);
        const cerca = nd.mesh.getWorldPosition(v1).distanceTo(camera.position) < LEJOS;
        lod(nd, cerca);
        const quieta = sobrio() || !cerca; // escondida no se anima; con gráficos bajos se dibuja quieta
        if (cerca && (!quieta || !nd.piel.quieta)) nd.piel.anima(t, quieta ? 0 : dt * vista.vel, nd.act, solV);
        nd.piel.quieta = quieta;
      }
      nd.tecleo.visible = vista.detalle && (e === 'trabajando' || e === 'pensando'); // «escribiendo…»
      // razonando (sin salida reciente) la superficie ondula; en cuanto llega texto o una herramienta, se calma y el tecleo gira rápido
      const escribiendo = nd.tecleo.visible && t - nd.escribio < 1.5, razona = nd.tecleo.visible && !escribiendo && !reducir();
      if (razona && !nd.razona) M.efectos.pensando++;
      nd.razona = razona;
      nd.onda += ((razona ? 1 : escribiendo && !reducir() ? .2 : 0) - nd.onda) * Math.min(1, dt * 5);
      if (nd.onda < .003) nd.onda = 0;
      if (nd.onda || nd.uni.uOnda.value) { nd.uni.uOnda.value = nd.onda; nd.uni.uT.value = t; }
      if (nd.tecleo.visible && !reducir()) nd.tecleo.rotation.y += dt * (escribiendo ? 7.5 : 2.2);
      nd.mesh.getWorldPosition(v1);
      const pos = nd.linea.geometry.attributes.position; pos.setXYZ(0, 0, 0, 0); pos.setXYZ(1, v1.x - centro.x, v1.y - centro.y, v1.z - centro.z); pos.needsUpdate = true;
      const vivo = nd.vuelo > 0;
      nd.linea.material.color.copy(vivo ? colores.ambar : colores.linea);
      nd.linea.material.opacity = vista.foco && vista.foco !== nd.id ? .15 : vivo ? 1 : .55;
      // detrás del núcleo y cerca de él en pantalla: su etiqueta se atenúa
      const dNodo = camera.position.distanceTo(v1); v2.copy(v1).project(camera);
      const tras = dNodo > dNucleo && Math.hypot((v2.x - pcx) * W / 2, (v2.y - pcy) * H / 2) < 80;
      if (tras !== nd.tras) { nd.tras = tras; nd.label.classList.toggle('tras', tras); }
      escalar(nd, dNodo);
      eclipsar(nd, vista.eclipse?.(nd.id) ?? null); // (pisa v1-v3: va al final del nodo)
      if (nd.sale !== null) { // quitado del equipo: se encoge y se va
        const k = Math.min(1, (t - nd.sale) / .8);
        nd.mesh.scale.setScalar(Math.max(.001, 1 - k)); nd.aro.material.opacity *= 1 - k; nd.linea.material.opacity *= 1 - k;
        if (k >= 1) soltarOrbe(nd.id);
      }
    });
    escalar(N, dNucleo);
    // Órbitas con profundidad: solo si la cámara se movió, cerca del sistema y de calidad media para arriba.
    if (vista.detalle && (M.calidadEscena?.() ?? 3) >= 3 && camera.position.distanceToSquared(camAros) > 4) {
      camAros.copy(camera.position);
      nodos.forEach(nd => forma(nd.aro, nd.orbita, dNucleo, 0));
    }
    const popN = Math.max(0, 1 - (t - N.pulso) / .6), tec = reducir() ? 0 : Math.max(0, 1 - (t - (vista.tecla ?? -9)) / .25); // tecla: el director te escucha (v30)
    // Masa por cuota (v31): cuota llena = sol grande y de su color; poca cuota = chico y apagándose al rojo.
    // Al renovarse la cuota o cambiar de cuenta, el sol renace: se infla, destella y suelta dos ondas.
    const resta = vista.restante ?? null, metaMasa = resta === null ? 1 : .55 + .75 * resta;
    if (N.masa === undefined) { N.masa = metaMasa; N.resta = resta; N.cuenta = vista.cuentaDir; N.renace = -9; }
    if ((resta !== null && N.resta !== null && resta - N.resta > .25) || (vista.cuentaDir && N.cuenta && vista.cuentaDir !== N.cuenta)) {
      N.renace = t; M.efectos.renace = (M.efectos.renace ?? 0) + 1;
      if (!sobrio()) { onda(N.mesh, colores.ambar, 140); setTimeout(() => onda(N.mesh, colores.ambar, 220), 260); }
    }
    N.resta = resta; N.cuenta = vista.cuentaDir ?? N.cuenta;
    N.masa += (metaMasa - N.masa) * (reducir() ? 1 : Math.min(1, dt * 1.5));
    const ren = Math.max(0, 1 - (t - N.renace) / 1.6), inflar = sobrio() ? 0 : Math.sin(Math.min(1, (t - N.renace) / 1.6) * Math.PI) * .35 * (ren > 0 ? 1 : 0);
    const rojo = resta === null ? 0 : Math.min(1, Math.max(0, (.4 - resta) / .4)) * (1 - ren);
    N.tintes ??= [matNucleo, ...[N.brillo, ...N.jaulas, N.halo].map(o => o.material)].map(m => [m.color, m.color.clone()]); // matNucleo: con piel de sol el núcleo dibuja otro material
    for (const [c, base] of N.tintes) c.copy(base).lerp(colores.berm, rojo * .85).multiplyScalar(1 - rojo * .3 + ren * .4);
    nucleo.scale.setScalar(N.masa + inflar); // todo el sol (esfera, jaulas y halo) gana o pierde masa
    N.mesh.scale.setScalar((vista.piensa && !reducir() ? 1 + .08 * Math.sin(t * 5) : 1 + (reducir() ? 0 : .02 * Math.sin(t * 1.5))) + (reducir() ? 0 : popN * .2) + tec * .045);
    N.halo.material.opacity = Math.min(1, (vista.piensa ? .95 : .7) + tec * .2 + ren * .3) * vista.atenuado(opc.id) * (1 - rojo * .4);
    for (let i = pulsos.length - 1; i >= 0; i--) { // partículas
      const p = pulsos[i], k = Math.min(1, (t - p.t0) / p.dur);
      posMundo(p.id, v1).sub(centro);
      const roto = p.falla ? Math.max(0, k - .5) * 2 : 0; // un error se quiebra a mitad de camino
      p.g.children.forEach((m, j) => {
        const kk = Math.max(0, (p.falla ? Math.min(k, .5) : k) - j * .04), e = kk * kk * (3 - 2 * kk);
        m.position.lerpVectors(cero, v1, p.reversa ? 1 - e : e);
        if (m.userData.sonda) { // la nariz va hacia donde viaja; el tamaño compensa la distancia (≈ 12 px siempre)
          m.quaternion.setFromUnitVectors(EJE_Z, v3.copy(v1).normalize().multiplyScalar(p.reversa ? -1 : 1));
          m.scale.setScalar(Math.min(14, Math.max(2, dNucleo / 320)));
        }
        if (roto) {
          m.position.x += Math.cos(j * 1.9) * roto * 34; m.position.y += Math.sin(j * 2.6) * roto * 34; m.position.z += Math.sin(j * 1.3) * roto * 22;
          m.material.opacity = (1 - j * .22) * (1 - roto);
        }
      });
      if (!p.reversa && k < 1) { // estela: el rastro se apaga en 0,8 s (pedido del usuario)
        const c = v2.copy(p.g.children[0].position).add(centro);
        mota(c.x + (Math.random() - .5) * 2.4, c.y + (Math.random() - .5) * 2.4, c.z + (Math.random() - .5) * 2.4,
          (Math.random() - .5) * 14, (Math.random() - .5) * 14, (Math.random() - .5) * 14, p.color, .8);
      }
      if (k >= 1) {
        soltarPulso(p);
        pulsos.splice(i, 1);
        if (p.falla) continue;
        const destino = p.reversa ? N : nodos.get(p.id);
        if (destino) { destino.pulso = t; onda(destino.mesh, p.color, p.reversa ? 70 : 34); }
      }
    }
    for (let i = etArch.length - 1; i >= 0; i--) if (t - etArch[i].t0 > 1.4) { etArch[i].et.removeFromParent(); etArch.splice(i, 1); }
    for (let i = ondas.length - 1; i >= 0; i--) {
      const o = ondas[i], k = Math.min(1, (t - o.t0) / .7);
      o.sp.scale.setScalar(o.tam * (.6 + 1.8 * k)); o.sp.material.opacity = .9 * (1 - k);
      if (k >= 1) { o.sp.removeFromParent(); o.sp.material.dispose(); ondas.splice(i, 1); }
    }
  }

  /** Quita el sistema de la escena y libera lo suyo (las texturas compartidas se quedan). */
  function destruir() {
    limpiar();
    grupo.traverse(o => {
      if (o.isCSS2DObject) o.element.remove();
      o.geometry?.dispose();
      for (const m of [o.material].flat()) m?.dispose();
    });
    grupo.removeFromParent();
  }

  return {grupo, centro, nucleo: N, nodos, pulsos, cuadro, pulso, limpiar, escribe, oir, archivo, nacer, barrido, agregar, quitar, recolorear, posMundo, destruir, cambiarCerebro,
    objetivos: () => [N.mesh, ...[...nodos.values()].map(nd => nd.mesh)],
    idDe: mesh => mesh === N.mesh ? opc.id : [...nodos.values()].find(nd => nd.mesh === mesh)?.id};
}
