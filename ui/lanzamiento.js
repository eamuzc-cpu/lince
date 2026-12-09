/* La creación de un director hijo: la referencia aprobada (.equipo/cohetes/lanzamiento.html, Nave B) DENTRO de la escena de
   Órbitas (v26). Todo cuelga de una raíz en el centro del principal, girada y escalada para que su planeta lejano coincida
   con el sitio real del hijo: mismo renderer, misma cámara y controles. El director y el planeta de la referencia no se
   dibujan: son los de verdad. */
/** La Nave B suelta y armada (la luna-enlace de cada hijo). */
export const crearNave = THREE => crearLanzamiento({THREE, soloNave: true});

export function crearLanzamiento({THREE, camera, controls, lienzo, contenedor, h, escena, destino, alNacer, alTerminar, soloNave}) {
/* ============================================================================
   1. CONFIGURACIÓN, PALETA Y TABLA DE FASES (50.5 s en bucle)
   ============================================================================ */
const COLORS = {
  bg:      0x0b0d10,
  hull:    0x11151d,
  collar:  0x161c28,
  amber:   0xE59A38,
  amberHi: 0xffe0a8,
  purple:  0x7C4DFF,
  blue:    0x4A8DFF,
  cyan:    0x2CE6F5,
  cyanHi:  0xaef7ff,
  white:   0xdce3ec,
  muted:   0x7c8b9e,
  virgin:  0x1a212b,
  virginW: 0x455366,
};

const C_PURPLE      = new THREE.Color(COLORS.purple);
const C_BLUE        = new THREE.Color(COLORS.blue);
const C_CYAN        = new THREE.Color(COLORS.cyan);
const C_AMBER       = new THREE.Color(COLORS.amber);
const C_VIRGIN      = new THREE.Color(COLORS.virgin);
const C_VIRGIN_WIRE = new THREE.Color(COLORS.virginW);

const PHASES = [
  { id: "director",  name: "Director principal",      detail: "Núcleo maestro y agentes en órbita",            duration: 3.5 },
  { id: "assembly",  name: "Armado del cohete",       detail: "Ensamblaje pieza a pieza desde el director",    duration: 8.5 },
  { id: "countdown", name: "Cuenta regresiva 10 → 0", detail: "Rotor en aceleración · pre-ignición",           duration: 10.0 },
  { id: "liftoff",   name: "Despegue",                detail: "Ignición principal · cámara en persecución",    duration: 4.5 },
  { id: "cruise",    name: "Viaje interestelar",      detail: "Travesía larga hacia el planeta virgen lejano", duration: 10.5 },
  { id: "arrival",   name: "Llegada y descenso",      detail: "Retrofreno · captura lunar · cápsula",          duration: 5.5 },
  { id: "birth",     name: "Nacimiento de director",  detail: "Núcleo hijo · nave-luna de enlace · 3 órbitas", duration: 8.0 },
];

let accTime = 0;
for (const p of PHASES) {
  p.start = accTime;
  accTime += p.duration;
  p.end = accTime;
}
const TOTAL_DURATION = accTime; // 50.5 s

const ASSEMBLY_STEPS = [
  { key: "spine",   label: "1/9 · Espina hexagonal",   anchor: new THREE.Vector3( 0.03, 0.00, 0) },
  { key: "collar",  label: "2/9 · Collar y bridas",    anchor: new THREE.Vector3( 0.00, 0.00, 0) },
  { key: "arms",    label: "3/9 · Brazos a 90°",       anchor: new THREE.Vector3( 0.00, 0.42, 0) },
  { key: "ring2",   label: "4/9 · Anillo chico (R2)",  anchor: new THREE.Vector3( 0.20, 0.56, 0) },
  { key: "ring1",   label: "5/9 · Anillo grande (R1)", anchor: new THREE.Vector3(-0.18, 0.82, 0) },
  { key: "bridges", label: "6/9 · Puentes y codos",    anchor: new THREE.Vector3( 0.01, 0.56, 0) },
  { key: "modules", label: "7/9 · Módulos orbitales",  anchor: new THREE.Vector3(-0.08, 0.72, 0) },
  { key: "capsule", label: "8/9 · Cápsula de proa",    anchor: new THREE.Vector3( 0.50, 0.00, 0) },
  { key: "nozzle",  label: "9/9 · Tobera octogonal",   anchor: new THREE.Vector3(-0.84, 0.00, 0) },
];

/* Coordenadas 3D y órbita lunar baja alrededor del planeta virgen / director hijo (más lejano: ~232 u) */
const MAIN_DIR_POS  = new THREE.Vector3(0, 0, 0);
const LAUNCH_POS    = new THREE.Vector3(5.8, 0.9, 1.4);
const PLANET_POS    = new THREE.Vector3(215.0, 7.5, -86.0);
const PLANET_RADIUS = 1.45;

// Órbita baja e inclinada de la nave-luna (más cercana que las órbitas de los 3 subagentes: 4.8, 6.1, 7.4)
const MOON_ORBIT_R      = 3.35;
const MOON_ORBIT_EULER  = new THREE.Euler(-0.36, 0.14, 0.28, "XYZ");
const MOON_ORBIT_QUAT   = new THREE.Quaternion().setFromEuler(MOON_ORBIT_EULER);
const MOON_ENTER_ANGLE  = 1.85; // entra por delante-izquierda del planeta en dirección +X (cero oclusión)
const MOON_ORBIT_W      = -0.62; // rad/s en órbita lunar continua (sentido tangente a la llegada)

function evalMoonOrbit(theta, outPos, outTan) {
  const c = Math.cos(theta);
  const s = Math.sin(theta);
  outPos.set(c * MOON_ORBIT_R, 0, s * MOON_ORBIT_R).applyQuaternion(MOON_ORBIT_QUAT).add(PLANET_POS);
  if (outTan) {
    // Dirección tangente de θ decreciente (MOON_ORBIT_W < 0): (+sin, 0, -cos)
    outTan.set(s, 0, -c).applyQuaternion(MOON_ORBIT_QUAT).normalize();
  }
  return outPos;
}

const ORBIT_ENTRY_POS = new THREE.Vector3();
const ORBIT_ENTRY_TAN = new THREE.Vector3();
evalMoonOrbit(MOON_ENTER_ANGLE, ORBIT_ENTRY_POS, ORBIT_ENTRY_TAN);

// Curva de vuelo larga (~232 u) que culmina tangente a la órbita lunar baja
const FLIGHT_CURVE = new THREE.CubicBezierCurve3(
  LAUNCH_POS.clone(),
  new THREE.Vector3(44.0, 14.5, -10.5),
  ORBIT_ENTRY_POS.clone().addScaledVector(ORBIT_ENTRY_TAN, -58.0).add(new THREE.Vector3(-14, 11.5, 10)),
  ORBIT_ENTRY_POS.clone()
);

/* Perfil C2 continuo a través de fase 4 (4.5s) + fase 5 (10.5s) + retrofreno (2.0s) = 17.0s */
const T_LIFTOFF = PHASES[3].duration; // 4.5
const T_CRUISE  = PHASES[4].duration; // 10.5
const T_RETRO   = 2.0;
const V_CRUISE  = 1 / (0.5 * T_LIFTOFF + T_CRUISE + 0.5 * T_RETRO);

/* ============================================================================
   2. UTILIDADES MATEMÁTICAS Y TEXTURAS PROCEDURALES
   ============================================================================ */
const clamp01 = x => Math.max(0, Math.min(1, x));
const smoothstep = (e0, e1, x) => {
  const t = clamp01((x - e0) / (e1 - e0));
  return t * t * (3 - 2 * t);
};
const easeOutCubic = u => 1 - Math.pow(1 - clamp01(u), 3);
const easeInOutQuad = u => {
  const t = clamp01(u);
  return t < 0.5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2;
};
const easeInQuad = u => {
  const t = clamp01(u);
  return t * t;
};
function smoothstepIntegral(u) {
  const t = clamp01(u);
  return t * t * t - 0.5 * t * t * t * t;
}

function evalFlightProfile(flightSec) {
  if (flightSec <= 0) return { s: 0, vNorm: 0 };
  if (flightSec <= T_LIFTOFF) {
    const u = flightSec / T_LIFTOFF;
    return { s: V_CRUISE * T_LIFTOFF * smoothstepIntegral(u), vNorm: smoothstep(0, 1, u) };
  }
  if (flightSec <= T_LIFTOFF + T_CRUISE) {
    const s0 = V_CRUISE * T_LIFTOFF * 0.5;
    return { s: s0 + V_CRUISE * (flightSec - T_LIFTOFF), vNorm: 1 };
  }
  if (flightSec <= T_LIFTOFF + T_CRUISE + T_RETRO) {
    const u = (flightSec - (T_LIFTOFF + T_CRUISE)) / T_RETRO;
    const s0 = V_CRUISE * (0.5 * T_LIFTOFF + T_CRUISE);
    return { s: Math.min(1, s0 + V_CRUISE * T_RETRO * (u - smoothstepIntegral(u))), vNorm: 1 - smoothstep(0, 1, u) };
  }
  return { s: 1, vNorm: 0 };
}

function makeGlowTexture() {
  const size = 64;
  const c = document.createElement("canvas");
  c.width = c.height = size;
  const ctx = c.getContext("2d");
  const g = ctx.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2);
  g.addColorStop(0.0,  "rgba(255,255,255,1.0)");
  g.addColorStop(0.22, "rgba(255,255,255,0.55)");
  g.addColorStop(0.55, "rgba(255,255,255,0.14)");
  g.addColorStop(1.0,  "rgba(255,255,255,0.0)");
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, size, size);
  const tex = new THREE.CanvasTexture(c);
  tex.needsUpdate = true;
  return tex;
}

function makeHaloSprite(tex, colorHex, scale, opacity) {
  const mat = new THREE.SpriteMaterial({
    map: tex,
    color: colorHex,
    transparent: true,
    opacity,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
  });
  const sp = new THREE.Sprite(mat);
  sp.scale.setScalar(scale);
  return sp;
}

const _matBasis = new THREE.Matrix4();
const _vUp = new THREE.Vector3();
const _vRight = new THREE.Vector3();
const _worldUp = new THREE.Vector3(0, 1, 0);
const _qRoll = new THREE.Quaternion();
const _axisX = new THREE.Vector3(1, 0, 0);

function orientAlongTangent(targetQuat, forward, bankAngle = 0) {
  _vRight.crossVectors(forward, _worldUp);
  if (_vRight.lengthSq() < 1e-5) _vRight.set(0, 0, 1);
  else _vRight.normalize();
  _vUp.crossVectors(_vRight, forward).normalize();
  _matBasis.makeBasis(forward, _vUp, _vRight);
  targetQuat.setFromRotationMatrix(_matBasis);
  if (Math.abs(bankAngle) > 1e-4) {
    _qRoll.setFromAxisAngle(_axisX, bankAngle);
    targetQuat.multiply(_qRoll);
  }
  return targetQuat;
}

/* ============================================================================
   3. NAVE B («DOBLE ROTOR ORTOGONAL») ENSAMBLABLE + ANTENA + MODO ÁMBAR
   ============================================================================ */
function makeGradEdgeLines(geom, xMin, xMax) {
  const edges = new THREE.EdgesGeometry(geom, 24);
  const pos = edges.attributes.position;
  const cols = new Float32Array(pos.count * 3);
  const tmp = new THREE.Color();
  for (let i = 0; i < pos.count; i++) {
    const t = clamp01((pos.getX(i) - xMin) / (xMax - xMin));
    tmp.copy(C_PURPLE).lerp(C_BLUE, t);
    cols[i * 3] = tmp.r;
    cols[i * 3 + 1] = tmp.g;
    cols[i * 3 + 2] = tmp.b;
  }
  edges.setAttribute("color", new THREE.BufferAttribute(cols, 3));
  return new THREE.LineSegments(edges, new THREE.LineBasicMaterial({ color: 0xffffff, vertexColors: true, transparent: true, opacity: 1 }));
}

function makeCircleOutline(radius, segments, colorHex) {
  const pts = [];
  for (let i = 0; i <= segments; i++) {
    const a = (i / segments) * Math.PI * 2;
    pts.push(new THREE.Vector3(0, Math.cos(a) * radius, Math.sin(a) * radius));
  }
  const geo = new THREE.BufferGeometry().setFromPoints(pts);
  return new THREE.Line(geo, new THREE.LineBasicMaterial({ color: colorHex, transparent: true, opacity: 1 }));
}

function buildNaveB(glowTex) {
  const root = new THREE.Group();
  const shakeGroup = new THREE.Group();
  root.add(shakeGroup);
  const rotor = new THREE.Group();
  shakeGroup.add(rotor);

  const parts = {};
  for (const st of ASSEMBLY_STEPS) {
    const g = new THREE.Group();
    g.name = "part_" + st.key;
    parts[st.key] = { key: st.key, group: g, edges: [], fills: [], anchor: st.anchor.clone() };
  }
  shakeGroup.add(parts.spine.group, parts.capsule.group, parts.nozzle.group);
  rotor.add(parts.collar.group, parts.arms.group, parts.ring2.group, parts.ring1.group, parts.bridges.group, parts.modules.group);

  // Registro de materiales que cambian a ámbar al cortar el enlace
  const tintTargets = [];
  const registerTint = (mat, baseHex, isVertexColored = false) => {
    tintTargets.push({ mat, baseHex, isVertexColored });
    return mat;
  };
  const registerEdge = (part, lineObj, tintBaseHex = null, isVertexColored = false) => {
    part.edges.push({ obj: lineObj, totalCount: lineObj.geometry.attributes.position.count });
    if (tintBaseHex !== null) registerTint(lineObj.material, tintBaseHex, isVertexColored);
    return lineObj;
  };
  const registerFill = (part, mat, baseOpacity = 1, tintBaseHex = null) => {
    mat.transparent = true;
    part.fills.push({ mat, baseOpacity });
    if (tintBaseHex !== null) registerTint(mat, tintBaseHex, false);
    return mat;
  };
  const addPolyPart = (part, parent, geom, fillHex, edgeHex, gradRange) => {
    const fillMat = registerFill(part, new THREE.MeshBasicMaterial({ color: fillHex, opacity: 1 }), 1);
    const mesh = new THREE.Mesh(geom, fillMat);
    const edgeObj = gradRange
      ? registerEdge(part, makeGradEdgeLines(geom, gradRange[0], gradRange[1]), 0xffffff, true)
      : registerEdge(
          part,
          new THREE.LineSegments(
            new THREE.EdgesGeometry(geom, 24),
            new THREE.LineBasicMaterial({ color: edgeHex, transparent: true, opacity: 1 })
          ),
          edgeHex,
          false
        );
    mesh.add(edgeObj);
    parent.add(mesh);
    return mesh;
  };

  /* 1. ESPINA hexagonal + aguja de sensores (X = +0.92) + baliza de antena (X = +1.04) */
  let antennaBeacon, antennaBeaconMat, antennaHalo;
  {
    const p = parts.spine;
    const spineGeo = new THREE.CylinderGeometry(0.09, 0.09, 1.62, 6);
    spineGeo.rotateZ(-Math.PI / 2);
    const spine = addPolyPart(p, p.group, spineGeo, COLORS.hull, COLORS.white, [-0.81, 0.81]);
    spine.position.x = 0.03;

    const needleGeo = new THREE.ConeGeometry(0.05, 0.22, 4);
    needleGeo.rotateZ(-Math.PI / 2);
    const nMat = registerFill(p, new THREE.MeshBasicMaterial({ color: COLORS.cyan, opacity: 1 }), 1, COLORS.cyan);
    const needle = new THREE.Mesh(needleGeo, nMat);
    needle.add(registerEdge(
      p,
      new THREE.LineSegments(
        new THREE.EdgesGeometry(needleGeo, 20),
        new THREE.LineBasicMaterial({ color: COLORS.cyanHi, transparent: true, opacity: 0.9 })
      ),
      COLORS.cyanHi
    ));
    needle.position.x = 0.92;
    p.group.add(needle);

    // Punta de antena que parpadea al emitir hacia el Director principal
    antennaBeaconMat = new THREE.MeshBasicMaterial({ color: COLORS.cyanHi });
    antennaBeacon = new THREE.Mesh(new THREE.SphereGeometry(0.045, 10, 8), antennaBeaconMat);
    antennaBeacon.position.set(1.04, 0, 0);
    antennaBeacon.visible = false;
    antennaHalo = makeHaloSprite(glowTex, COLORS.cyan, 0.72, 0.0);
    antennaBeacon.add(antennaHalo);
    p.group.add(antennaBeacon);
  }

  /* 2. COLLAR central + 2 bridas cian */
  {
    const p = parts.collar;
    const collarGeo = new THREE.CylinderGeometry(0.16, 0.16, 0.46, 8);
    collarGeo.rotateZ(-Math.PI / 2);
    addPolyPart(p, p.group, collarGeo, COLORS.collar, null, [-0.23, 0.23]);

    [-0.23, 0.23].forEach(x => {
      const bridaGeo = new THREE.TorusGeometry(0.17, 0.014, 6, 18);
      bridaGeo.rotateY(Math.PI / 2);
      const bMat = registerFill(p, new THREE.MeshBasicMaterial({ color: COLORS.cyan, opacity: 1 }), 1, COLORS.cyan);
      const brida = new THREE.Mesh(bridaGeo, bMat);
      brida.position.x = x;
      p.group.add(brida);

      const outline = registerEdge(p, makeCircleOutline(0.17, 24, COLORS.cyan), COLORS.cyan);
      outline.position.x = x;
      p.group.add(outline);
    });
  }

  /* 3. BRAZOS a 90° */
  {
    const p = parts.arms;
    for (let i = 0; i < 4; i++) {
      const h = new THREE.Group();
      h.rotation.x = (i * Math.PI) / 2;
      p.group.add(h);
      const a1 = addPolyPart(p, h, new THREE.BoxGeometry(0.055, 0.66, 0.055), COLORS.hull, COLORS.purple);
      a1.position.set(-0.18, 0.49, 0);
      const a2 = addPolyPart(p, h, new THREE.BoxGeometry(0.045, 0.40, 0.045), COLORS.hull, COLORS.blue);
      a2.position.set(0.20, 0.36, 0);
    }
  }

  /* 4. ANILLO CHICO R2 (r = 0.56, X = +0.20) */
  {
    const p = parts.ring2;
    const r2Geo = new THREE.TorusGeometry(0.56, 0.028, 6, 32);
    r2Geo.rotateY(Math.PI / 2);
    const r2Mat = registerFill(p, new THREE.MeshBasicMaterial({ color: COLORS.blue, opacity: 1 }), 1, COLORS.blue);
    const r2Mesh = new THREE.Mesh(r2Geo, r2Mat);
    r2Mesh.position.x = 0.20;
    p.group.add(r2Mesh);

    const oIn  = registerEdge(p, makeCircleOutline(0.535, 48, COLORS.cyan), COLORS.cyan);
    const oOut = registerEdge(p, makeCircleOutline(0.585, 48, COLORS.blue), COLORS.blue);
    oIn.position.x = oOut.position.x = 0.20;
    p.group.add(oIn, oOut);
  }

  /* 5. ANILLO GRANDE R1 (r = 0.82, X = -0.18) */
  {
    const p = parts.ring1;
    const r1Geo = new THREE.TorusGeometry(0.82, 0.032, 6, 36);
    r1Geo.rotateY(Math.PI / 2);
    const r1Mat = registerFill(p, new THREE.MeshBasicMaterial({ color: COLORS.purple, opacity: 1 }), 1, COLORS.purple);
    const r1Mesh = new THREE.Mesh(r1Geo, r1Mat);
    r1Mesh.position.x = -0.18;
    p.group.add(r1Mesh);

    const oIn  = registerEdge(p, makeCircleOutline(0.79, 56, COLORS.cyan), COLORS.cyan);
    const oOut = registerEdge(p, makeCircleOutline(0.85, 56, COLORS.purple), COLORS.purple);
    oIn.position.x = oOut.position.x = -0.18;
    p.group.add(oIn, oOut);
  }

  /* 6. PUENTES paralelos a X + codos con halo */
  {
    const p = parts.bridges;
    for (let i = 0; i < 4; i++) {
      const h = new THREE.Group();
      h.rotation.x = (i * Math.PI) / 2;
      p.group.add(h);

      const bridge = addPolyPart(p, h, new THREE.BoxGeometry(0.38, 0.045, 0.045), COLORS.hull, null, [-0.19, 0.19]);
      bridge.position.set(0.01, 0.56, 0);

      const eGeo = new THREE.OctahedronGeometry(0.045, 0);
      const eMat = registerFill(p, new THREE.MeshBasicMaterial({ color: COLORS.cyan, opacity: 1 }), 1, COLORS.cyan);
      const elbow = new THREE.Mesh(eGeo, eMat);
      elbow.position.set(-0.18, 0.56, 0);
      elbow.add(registerEdge(
        p,
        new THREE.LineSegments(
          new THREE.EdgesGeometry(eGeo, 15),
          new THREE.LineBasicMaterial({ color: COLORS.cyanHi, transparent: true, opacity: 0.9 })
        ),
        COLORS.cyanHi
      ));
      h.add(elbow);

      const haloMat = registerFill(p, new THREE.MeshBasicMaterial({
        color: COLORS.cyan,
        transparent: true,
        opacity: 0.22,
        blending: THREE.AdditiveBlending,
        depthWrite: false,
        side: THREE.DoubleSide,
      }), 0.22, COLORS.cyan);
      const eHalo = new THREE.Mesh(new THREE.RingGeometry(0.052, 0.09, 14), haloMat);
      eHalo.rotation.y = Math.PI / 2;
      eHalo.position.set(-0.18, 0.56, 0);
      h.add(eHalo);
    }
  }

  /* 7. MÓDULOS (8 en R1 + 4 en R2) */
  {
    const p = parts.modules;
    for (let i = 0; i < 4; i++) {
      const h0 = new THREE.Group();
      h0.rotation.x = (i * Math.PI) / 2;
      p.group.add(h0);
      const node = addPolyPart(p, h0, new THREE.BoxGeometry(0.15, 0.19, 0.14), COLORS.hull, COLORS.purple);
      node.position.set(-0.18, 0.82, 0);

      const h45 = new THREE.Group();
      h45.rotation.x = Math.PI / 4 + (i * Math.PI) / 2;
      p.group.add(h45);
      const hab1 = addPolyPart(p, h45, new THREE.BoxGeometry(0.15, 0.19, 0.14), COLORS.hull, COLORS.purple);
      hab1.position.set(-0.18, 0.82, 0);
      const hab2 = addPolyPart(p, h45, new THREE.BoxGeometry(0.14, 0.16, 0.12), COLORS.hull, COLORS.blue);
      hab2.position.set(0.20, 0.56, 0);
    }
  }

  /* 8. CÁPSULA acoplada en proa (X = +0.50) */
  let capAttached;
  {
    const p = parts.capsule;
    const capGeo = new THREE.OctahedronGeometry(0.14, 0);
    capGeo.scale(1.1, 0.85, 0.85);
    const cMat = registerFill(p, new THREE.MeshBasicMaterial({ color: COLORS.cyan, opacity: 1 }), 1);
    capAttached = new THREE.Mesh(capGeo, cMat);
    capAttached.add(registerEdge(
      p,
      new THREE.LineSegments(
        new THREE.EdgesGeometry(capGeo, 15),
        new THREE.LineBasicMaterial({ color: COLORS.white, transparent: true, opacity: 0.9 })
      )
    ));
    capAttached.position.x = 0.50;
    p.group.add(capAttached);
  }

  /* 9. TOBERA octogonal (X = -0.84) */
  {
    const p = parts.nozzle;
    const nozGeo = new THREE.CylinderGeometry(0.09, 0.15, 0.18, 8);
    nozGeo.rotateZ(-Math.PI / 2);
    const noz = addPolyPart(p, p.group, nozGeo, COLORS.hull, COLORS.white);
    noz.position.x = -0.84;
  }

  /* Llama principal + halo aditivo + 2 micro-plumas frontales de retrofreno */
  const flameMat = new THREE.MeshBasicMaterial({ color: COLORS.cyan, transparent: true, opacity: 0.85 });
  const flameGeo = new THREE.ConeGeometry(0.10, 0.48, 6);
  flameGeo.rotateZ(Math.PI / 2);
  flameGeo.translate(-0.24, 0, 0);
  const flame = new THREE.Mesh(flameGeo, flameMat);
  flame.position.x = -0.92;
  flame.visible = false;
  shakeGroup.add(flame);

  const flameHaloMat = new THREE.MeshBasicMaterial({
    color: COLORS.cyan,
    transparent: true,
    opacity: 0.22,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
  });
  const flameHaloGeo = new THREE.ConeGeometry(0.19, 0.72, 6);
  flameHaloGeo.rotateZ(Math.PI / 2);
  flameHaloGeo.translate(-0.34, 0, 0);
  const flameHalo = new THREE.Mesh(flameHaloGeo, flameHaloMat);
  flameHalo.position.x = -0.90;
  flameHalo.visible = false;
  shakeGroup.add(flameHalo);

  const retroGroup = new THREE.Group();
  retroGroup.visible = false;
  const retroMat = new THREE.MeshBasicMaterial({
    color: COLORS.cyan,
    transparent: true,
    opacity: 0.85,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
  });
  [-0.14, 0.14].forEach(y => {
    const rg = new THREE.ConeGeometry(0.04, 0.28, 5);
    rg.rotateZ(-Math.PI / 2);
    rg.translate(0.14, 0, 0);
    const rm = new THREE.Mesh(rg, retroMat);
    rm.position.set(0.64, y, 0);
    retroGroup.add(rm);
  });
  shakeGroup.add(retroGroup);

  let isAmberMode = false;
  function setAmberMode(active) {
    if (active === isAmberMode) return;
    isAmberMode = active;
    for (const t of tintTargets) {
      if (active) {
        t.mat.color.setHex(COLORS.amber);
        if (t.isVertexColored) {
          t.mat.vertexColors = false;
          t.mat.needsUpdate = true;
        }
      } else {
        t.mat.color.setHex(t.baseHex);
        if (t.isVertexColored) {
          t.mat.vertexColors = true;
          t.mat.needsUpdate = true;
        }
      }
    }
  }

  function setAntennaBlink(visible, intensity, amber) {
    antennaBeacon.visible = visible;
    if (!visible) return;
    const col = amber ? COLORS.amber : COLORS.cyan;
    const hi  = amber ? COLORS.amberHi : COLORS.cyanHi;
    antennaBeaconMat.color.setHex(intensity > 0.35 ? hi : col);
    antennaBeacon.scale.setScalar(0.85 + intensity * 0.75);
    antennaHalo.material.color.setHex(col);
    antennaHalo.material.opacity = 0.2 + intensity * 0.78;
    antennaHalo.scale.setScalar(0.55 + intensity * 0.95);
  }

  function setPartStyle(part, visible, edgeFrac, fillFrac) {
    part.group.visible = visible;
    if (!visible) return;
    const ef = clamp01(edgeFrac);
    const ff = clamp01(fillFrac);
    for (const e of part.edges) {
      e.obj.geometry.setDrawRange(0, Math.floor(e.totalCount * ef));
      e.obj.visible = ef > 0.005;
    }
    for (const f of part.fills) {
      f.mat.opacity = f.baseOpacity * ff;
    }
  }

  function setAllAssembled(assembled) {
    for (const st of ASSEMBLY_STEPS) {
      const part = parts[st.key];
      part.group.position.set(0, 0, 0);
      part.group.rotation.set(0, 0, 0);
      part.group.scale.setScalar(1);
      setPartStyle(part, assembled, assembled ? 1 : 0, assembled ? 1 : 0);
    }
  }

  return {
    root,
    shakeGroup,
    rotor,
    parts,
    capAttached,
    antennaBeacon,
    flame,
    flameMat,
    flameHalo,
    flameHaloMat,
    retroGroup,
    retroMat,
    setAmberMode,
    setAntennaBlink,
    setPartStyle,
    setAllAssembled,
  };
}

/* ============================================================================
   4. SISTEMAS DE DIRECTOR (PRINCIPAL Y HIJO) + ÓRBITA LUNAR + ENLACE
   ============================================================================ */

if (soloNave) {
  const glow = makeGlowTexture(), nave = buildNaveB(glow);
  nave.setAllAssembled(true); nave.setAmberMode(false);
  nave.flame.visible = nave.flameHalo.visible = nave.retroGroup.visible = false;
  return {nave, glow};
}

function buildMainDirector(glowTex) {
  const group = new THREE.Group();
  group.position.copy(MAIN_DIR_POS);

  const core = new THREE.Mesh(
    new THREE.SphereGeometry(2.2, 36, 24),
    new THREE.MeshBasicMaterial({ color: COLORS.amber })
  );
  const inner = new THREE.Mesh(
    new THREE.SphereGeometry(1.42, 24, 18),
    new THREE.MeshBasicMaterial({ color: COLORS.amberHi })
  );
  const cage1 = new THREE.Mesh(
    new THREE.IcosahedronGeometry(3.25, 1),
    new THREE.MeshBasicMaterial({ color: COLORS.amber, wireframe: true, transparent: true, opacity: 0.34 })
  );
  const cage2 = new THREE.Mesh(
    new THREE.IcosahedronGeometry(4.25, 1),
    new THREE.MeshBasicMaterial({ color: COLORS.amber, wireframe: true, transparent: true, opacity: 0.14 })
  );
  const halo = makeHaloSprite(glowTex, COLORS.amber, 16.5, 0.72);
  group.add(core, inner, cage1, cage2, halo);

  const polar = new THREE.PolarGridHelper(20, 12, 5, 64, 0x202a36, 0x161d26);
  polar.position.y = -6.2;
  polar.material.transparent = true;
  polar.material.opacity = 0.38;
  group.add(polar);

  const specs = [
    { r: 7.4,  color: 0x4CC9B0, tilt:  0.34, twist:  0.22, w: 0.24, th0: 0.5, rad: 0.38 },
    { r: 9.6,  color: 0x8FB8DE, tilt: -0.52, twist: -0.35, w: 0.19, th0: 2.1, rad: 0.42 },
    { r: 11.8, color: 0xB79CF2, tilt:  0.76, twist:  0.48, w: 0.15, th0: 3.9, rad: 0.36 },
    { r: 14.2, color: 0x8CC36A, tilt: -0.24, twist:  0.14, w: 0.13, th0: 5.2, rad: 0.44 },
    { r: 16.5, color: 0xE58FB0, tilt:  0.58, twist: -0.50, w: 0.11, th0: 1.3, rad: 0.35 },
  ];

  const orbs = specs.map(sp => {
    const plane = new THREE.Group();
    plane.rotation.set(sp.tilt, 0, sp.twist);
    group.add(plane);

    const ringPts = [];
    for (let i = 0; i < 96; i++) {
      const a = (i / 96) * Math.PI * 2;
      ringPts.push(new THREE.Vector3(Math.cos(a) * sp.r, 0, Math.sin(a) * sp.r));
    }
    plane.add(new THREE.LineLoop(
      new THREE.BufferGeometry().setFromPoints(ringPts),
      new THREE.LineBasicMaterial({ color: sp.color, transparent: true, opacity: 0.24 })
    ));

    const mesh = new THREE.Mesh(
      new THREE.SphereGeometry(sp.rad, 16, 12),
      new THREE.MeshBasicMaterial({ color: sp.color })
    );
    mesh.add(makeHaloSprite(glowTex, sp.color, sp.rad * 5.2, 0.34));
    plane.add(mesh);
    return { ...sp, mesh };
  });

  function update(elapsed) {
    cage1.rotation.y = elapsed * 0.18;
    cage1.rotation.x = elapsed * 0.08;
    cage2.rotation.y = -elapsed * 0.11;
    cage2.rotation.z = elapsed * 0.06;
    halo.scale.setScalar(16.5 * (1 + 0.03 * Math.sin(elapsed * 2.1)));
    for (const o of orbs) {
      const a = o.th0 + elapsed * o.w;
      o.mesh.position.set(Math.cos(a) * o.r, 0, Math.sin(a) * o.r);
    }
  }

  return { group, update };
}

function buildDestinationSystem(glowTex) {
  const group = new THREE.Group();
  group.position.copy(PLANET_POS);

  // Planeta virgen → núcleo del Director hijo (más pequeño que el principal)
  const planetMat = new THREE.MeshBasicMaterial({ color: COLORS.virgin });
  const planetMesh = new THREE.Mesh(new THREE.SphereGeometry(PLANET_RADIUS, 32, 22), planetMat);
  group.add(planetMesh);

  const wireMat = new THREE.MeshBasicMaterial({
    color: COLORS.virginW,
    wireframe: true,
    transparent: true,
    opacity: 0.34,
  });
  // Radio 1.075 para que las aristas del icosaedro envuelvan limpiamente la esfera sin recortarse
  const planetWire = new THREE.Mesh(new THREE.IcosahedronGeometry(PLANET_RADIUS * 1.075, 1), wireMat);
  group.add(planetWire);

  const innerMat = new THREE.MeshBasicMaterial({ color: COLORS.cyanHi, transparent: true, opacity: 0 });
  const innerCore = new THREE.Mesh(new THREE.SphereGeometry(PLANET_RADIUS * 0.62, 24, 16), innerMat);
  group.add(innerCore);

  // Jaulas del Director hijo (1.96 y 2.40, dejando espacio limpio a la órbita lunar en r = 3.25)
  const cage1Mat = new THREE.MeshBasicMaterial({ color: COLORS.blue, wireframe: true, transparent: true, opacity: 0 });
  const cage1 = new THREE.Mesh(new THREE.IcosahedronGeometry(1.96, 1), cage1Mat);
  const cage2Mat = new THREE.MeshBasicMaterial({ color: COLORS.cyan, wireframe: true, transparent: true, opacity: 0 });
  const cage2 = new THREE.Mesh(new THREE.IcosahedronGeometry(2.40, 1), cage2Mat);
  cage1.visible = cage2.visible = false;
  group.add(cage1, cage2);

  const halo = makeHaloSprite(glowTex, COLORS.blue, 10.8, 0);
  group.add(halo);

  // Traza sutil de la órbita lunar propia de la nave (r = 3.25, más cercana que los subagentes)
  const moonTrackPts = [];
  for (let i = 0; i <= 96; i++) {
    const a = (i / 96) * Math.PI * 2;
    moonTrackPts.push(new THREE.Vector3(Math.cos(a) * MOON_ORBIT_R, 0, Math.sin(a) * MOON_ORBIT_R));
  }
  const moonTrackMat = new THREE.LineDashedMaterial({
    color: COLORS.cyan,
    dashSize: 0.22,
    gapSize: 0.16,
    transparent: true,
    opacity: 0,
  });
  const moonTrack = new THREE.Line(new THREE.BufferGeometry().setFromPoints(moonTrackPts), moonTrackMat);
  moonTrack.quaternion.copy(MOON_ORBIT_QUAT);
  moonTrack.computeLineDistances();
  moonTrack.visible = false;
  group.add(moonTrack);

  // 3 anillos concéntricos de pulso al tocar superficie la cápsula
  const pulseRings = [0, 1, 2].map(() => {
    const mat = new THREE.MeshBasicMaterial({
      color: COLORS.cyan,
      transparent: true,
      opacity: 0,
      side: THREE.DoubleSide,
      blending: THREE.AdditiveBlending,
      depthWrite: false,
    });
    const ring = new THREE.Mesh(new THREE.RingGeometry(PLANET_RADIUS * 0.96, PLANET_RADIUS * 1.06, 48), mat);
    ring.visible = false;
    group.add(ring);
    return { ring, mat };
  });

  // 3 subagentes del Director hijo (en órbitas exteriores a la nave-luna: 4.8, 6.1, 7.4)
  const ORBIT_SEGS = 120;
  const subSpecs = [
    { r: 4.8, color: COLORS.cyan,   tilt:  0.34, twist:  0.24, th0: 0.4, w: 0.40, startU: 0.10 },
    { r: 6.1, color: COLORS.purple, tilt: -0.50, twist: -0.38, th0: 2.5, w: 0.32, startU: 0.18 },
    { r: 7.4, color: 0x4CC9B0,      tilt:  0.72, twist:  0.46, th0: 4.4, w: 0.26, startU: 0.26 },
  ];

  const subagents = subSpecs.map(sp => {
    const plane = new THREE.Group();
    plane.rotation.set(sp.tilt, 0, sp.twist);
    group.add(plane);

    const pts = [];
    for (let i = 0; i <= ORBIT_SEGS; i++) {
      const a = sp.th0 + (i / ORBIT_SEGS) * Math.PI * 2;
      pts.push(new THREE.Vector3(Math.cos(a) * sp.r, 0, Math.sin(a) * sp.r));
    }
    const orbitGeo = new THREE.BufferGeometry().setFromPoints(pts);
    orbitGeo.setDrawRange(0, 0);
    const orbitMat = new THREE.LineBasicMaterial({ color: sp.color, transparent: true, opacity: 0.52 });
    const orbitLine = new THREE.Line(orbitGeo, orbitMat);
    orbitLine.visible = false;
    plane.add(orbitLine);

    const orb = new THREE.Mesh(new THREE.SphereGeometry(0.32, 16, 12), new THREE.MeshBasicMaterial({ color: sp.color }));
    orb.add(makeHaloSprite(glowTex, sp.color, 1.85, 0.45));
    orb.visible = false;
    plane.add(orb);
    return { ...sp, plane, orbitGeo, orbitMat, orbitLine, orb, ORBIT_SEGS };
  });

  function setDormant() {
    planetMat.color.copy(C_VIRGIN);
    wireMat.color.copy(C_VIRGIN_WIRE);
    wireMat.opacity = 0.38;
    innerMat.opacity = 0;
    cage1.visible = cage2.visible = false;
    halo.material.opacity = 0;
    moonTrack.visible = false;
    moonTrackMat.opacity = 0;
    for (const pr of pulseRings) { pr.ring.visible = false; pr.mat.opacity = 0; }
    for (const s of subagents) {
      s.orb.visible = false;
      s.orbitLine.visible = false;
      s.orbitGeo.setDrawRange(0, 0);
    }
  }

  return {
    group,
    planetMesh,
    planetMat,
    planetWire,
    wireMat,
    innerCore,
    innerMat,
    cage1,
    cage1Mat,
    cage2,
    cage2Mat,
    halo,
    moonTrack,
    moonTrackMat,
    pulseRings,
    subagents,
    setDormant,
  };
}

/**
 * Enlace nave-luna ↔ Director principal:
 * - Línea tenue y punteada desde la antena de la nave hasta el Director principal.
 * - Pulso / haz fino (cian → morado) emitido cada ~2.2 s hacia el Director principal.
 * - Pool fijo de 6 paquetes de luz viajando en ambos sentidos (3 cian salientes, 3 ámbar entrantes).
 */
function buildDirectorLink(scene, glowTex) {
  // 1. Línea punteada tenue de enlace
  const linkPos = new Float32Array(6);
  const linkGeo = new THREE.BufferGeometry();
  linkGeo.setAttribute("position", new THREE.BufferAttribute(linkPos, 3));
  const linkMat = new THREE.LineDashedMaterial({
    color: COLORS.blue,
    dashSize: 0.72,
    gapSize: 0.56,
    transparent: true,
    opacity: 0,
  });
  const linkLine = new THREE.Line(linkGeo, linkMat);
  linkLine.frustumCulled = false;
  linkLine.visible = false;
  scene.add(linkLine);

  // 2. Pulso/haz fino direccional (cian → morado) que viaja desde la antena hacia el director principal
  const BEAM_N = 18;
  const beamPos = new Float32Array(BEAM_N * 3);
  const beamCol = new Float32Array(BEAM_N * 3);
  const tmpC = new THREE.Color();
  for (let i = 0; i < BEAM_N; i++) {
    const f = i / (BEAM_N - 1);
    tmpC.copy(C_CYAN).lerp(C_PURPLE, f);
    // Perfil suave: brillante al frente y desvanecido en la cola
    const env = Math.sin(f * Math.PI);
    beamCol[i * 3 + 0] = tmpC.r * env;
    beamCol[i * 3 + 1] = tmpC.g * env;
    beamCol[i * 3 + 2] = tmpC.b * env;
  }
  const beamGeo = new THREE.BufferGeometry();
  beamGeo.setAttribute("position", new THREE.BufferAttribute(beamPos, 3));
  beamGeo.setAttribute("color", new THREE.BufferAttribute(beamCol, 3));
  const beamMat = new THREE.LineBasicMaterial({
    vertexColors: true,
    transparent: true,
    opacity: 0,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
  });
  const pulseBeam = new THREE.Line(beamGeo, beamMat);
  pulseBeam.frustumCulled = false;
  pulseBeam.visible = false;
  scene.add(pulseBeam);

  // Aro de emisión breve en la antena
  const emitRingMat = new THREE.MeshBasicMaterial({
    color: COLORS.cyan,
    transparent: true,
    opacity: 0,
    side: THREE.DoubleSide,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
  });
  const emitRing = new THREE.Mesh(new THREE.RingGeometry(0.08, 0.14, 20), emitRingMat);
  emitRing.visible = false;
  scene.add(emitRing);

  // 3. Pool fijo de 6 paquetes de luz bidireccionales (3 nave→principal cian, 3 principal→nave ámbar)
  const packetGeo = new THREE.OctahedronGeometry(0.11, 0);
  const packets = Array.from({ length: 6 }, (_, i) => {
    const outbound = i < 3;
    const col = outbound ? COLORS.cyan : COLORS.amber;
    const mat = new THREE.MeshBasicMaterial({ color: col, transparent: true, opacity: 0.95 });
    const mesh = new THREE.Mesh(packetGeo, mat);
    const halo = makeHaloSprite(glowTex, col, 1.05, 0.72);
    mesh.add(halo);
    mesh.visible = false;
    scene.add(mesh);
    return {
      outbound,
      mesh,
      mat,
      halo,
      phaseOffset: (i % 3) / 3 + (outbound ? 0 : 0.17),
      speed: outbound ? 0.42 : 0.36, // ciclos por segundo sobre la ventana visible del enlace
    };
  });

  const _dir = new THREE.Vector3();

  function hide() {
    linkLine.visible = false;
    pulseBeam.visible = false;
    emitRing.visible = false;
    for (const p of packets) p.mesh.visible = false;
  }

  /**
   * Actualiza el enlace nave-luna ↔ Director principal.
   * Devuelve la intensidad de parpadeo de la antena (0..1).
   */
  function update(antennaWorldPos, activeFade, elapsed, linkCut, reduced, camera) {
    if (activeFade <= 0.01) {
      hide();
      return 0;
    }

    if (linkCut) {
      hide();
      // Parpadeo lento de alerta en ámbar cuando el enlace está cortado
      return 0.35 + 0.55 * (0.5 + 0.5 * Math.sin(elapsed * 4.5));
    }

    _dir.copy(MAIN_DIR_POS).sub(antennaWorldPos);
    const totalDist = _dir.length();
    if (totalDist < 0.1) {
      hide();
      return 0;
    }
    _dir.divideScalar(totalDist);

    // 1. Línea punteada tenue desde antena hasta el Director principal
    linkLine.visible = true;
    linkMat.opacity = 0.44 * activeFade;
    linkPos[0] = antennaWorldPos.x; linkPos[1] = antennaWorldPos.y; linkPos[2] = antennaWorldPos.z;
    linkPos[3] = MAIN_DIR_POS.x;    linkPos[4] = MAIN_DIR_POS.y;    linkPos[5] = MAIN_DIR_POS.z;
    linkGeo.attributes.position.needsUpdate = true;
    linkLine.computeLineDistances();

    // 2. Pulso / haz fino (cian → morado) cada 2.2 segundos
    const PERIOD = 2.2;
    const cyc = (elapsed % PERIOD) / PERIOD; // 0..1
    let antennaBlink = 0.08;

    if (!reduced && cyc < 0.46) {
      const pu = cyc / 0.46; // 0..1 durante el disparo del pulso
      const headDist = easeOutCubic(pu) * Math.min(72, totalDist);
      const tailDist = Math.max(0, headDist - 16.0 * (1 - 0.35 * pu));

      pulseBeam.visible = true;
      beamMat.opacity = (1 - pu * 0.85) * 0.95 * activeFade;
      for (let i = 0; i < BEAM_N; i++) {
        const d = THREE.MathUtils.lerp(tailDist, headDist, i / (BEAM_N - 1));
        beamPos[i * 3 + 0] = antennaWorldPos.x + _dir.x * d;
        beamPos[i * 3 + 1] = antennaWorldPos.y + _dir.y * d;
        beamPos[i * 3 + 2] = antennaWorldPos.z + _dir.z * d;
      }
      beamGeo.attributes.position.needsUpdate = true;

      // Aro de emisión en la antena
      const ringU = clamp01(pu * 2.2);
      emitRing.visible = ringU < 1;
      if (emitRing.visible) {
        emitRing.position.copy(antennaWorldPos);
        encarar(emitRing, camera);
        emitRing.scale.setScalar(0.8 + easeOutCubic(ringU) * 4.2);
        emitRingMat.opacity = (1 - ringU) * 0.85 * activeFade;
      }

      // Antena parpadea fuerte al emitir
      if (pu < 0.35) antennaBlink = Math.max(antennaBlink, 1 - pu / 0.35);
    } else {
      pulseBeam.visible = false;
      emitRing.visible = false;
    }

    // 3. Paquetes de luz en ambos sentidos por la línea de enlace
    const visibleSpan = Math.min(78, totalDist);
    for (const pk of packets) {
      if (reduced) {
        pk.mesh.visible = false;
        continue;
      }
      const u = (elapsed * pk.speed + pk.phaseOffset) % 1;
      // Saliente: 0 → visibleSpan ; Entrante: visibleSpan → 0
      const dist = pk.outbound ? u * visibleSpan : (1 - u) * visibleSpan;
      pk.mesh.visible = true;
      pk.mesh.position.copy(antennaWorldPos).addScaledVector(_dir, dist);
      pk.mesh.rotation.y = elapsed * 3.5;

      // Suavizado en los extremos (aparición lejana y llegada a antena)
      const edgeFade = smoothstep(0.0, 0.08, u) * (1 - smoothstep(0.88, 1.0, u));
      pk.mat.opacity = 0.95 * edgeFade * activeFade;
      pk.halo.material.opacity = 0.72 * edgeFade * activeFade;

      // Breve destello en la antena al despachar o recibir un paquete
      if ((pk.outbound && u < 0.08) || (!pk.outbound && u > 0.92)) {
        antennaBlink = Math.max(antennaBlink, 0.75);
      }
    }

    return antennaBlink;
  }

  return { hide, update };
}

/* ============================================================================
   5. POOLS FIJOS DE PARTÍCULAS, ESTRELLAS, LÍNEAS DE VELOCIDAD Y DESTELLOS
   ============================================================================ */
function buildPools(scene, glowTex) {
  /* 5.1 Estrellas con paralaje 3D (volumen amplio para todo el trayecto de ~232 u) */
  const STAR_COUNT = 560;
  const starPos = new Float32Array(STAR_COUNT * 3);
  const starCol = new Float32Array(STAR_COUNT * 3);
  const tmpC = new THREE.Color();
  for (let i = 0; i < STAR_COUNT; i++) {
    const u1 = ((i * 73.13 + 11) % 997) / 997;
    const u2 = ((i * 191.7 + 37) % 991) / 991;
    const u3 = ((i * 317.3 + 53) % 983) / 983;
    starPos[i * 3 + 0] = -80 + u1 * 420;
    starPos[i * 3 + 1] = -95 + u2 * 220;
    starPos[i * 3 + 2] = -210 + u3 * 310;
    const lum = 0.28 + (i % 7) * 0.08;
    tmpC.setRGB(lum * 0.86, lum * 0.92, lum * 1.0);
    starCol[i * 3 + 0] = tmpC.r;
    starCol[i * 3 + 1] = tmpC.g;
    starCol[i * 3 + 2] = tmpC.b;
  }
  const starGeo = new THREE.BufferGeometry();
  starGeo.setAttribute("position", new THREE.BufferAttribute(starPos, 3));
  starGeo.setAttribute("color", new THREE.BufferAttribute(starCol, 3));
  scene.add(new THREE.Points(
    starGeo,
    new THREE.PointsMaterial({ vertexColors: true, size: 1.5, sizeAttenuation: false, transparent: true, opacity: 0.72 })
  ));

  /* 5.2 Líneas de velocidad cortas (pool fijo de 48 segmentos) */
  const SPEED_COUNT = 48;
  const speedPos = new Float32Array(SPEED_COUNT * 2 * 3);
  const speedGeo = new THREE.BufferGeometry();
  speedGeo.setAttribute("position", new THREE.BufferAttribute(speedPos, 3));
  const speedMat = new THREE.LineBasicMaterial({ color: COLORS.cyan, transparent: true, opacity: 0 });
  const speedLines = new THREE.LineSegments(speedGeo, speedMat);
  speedLines.frustumCulled = false;
  speedLines.visible = false;
  scene.add(speedLines);

  const speedSeeds = Array.from({ length: SPEED_COUNT }, (_, i) => ({
    angle: (i / SPEED_COUNT) * Math.PI * 2 + (i % 5) * 0.37,
    radius: 2.2 + ((i * 29) % 19) * 0.42,
    phase: ((i * 41) % 100) / 100,
    len: 0.7 + (i % 4) * 0.35,
  }));

  /* 5.3 Partículas de chispas / escape (pool fijo de 72 puntos) */
  const PART_COUNT = 72;
  const partPos = new Float32Array(PART_COUNT * 3);
  const partCol = new Float32Array(PART_COUNT * 3);
  const partGeo = new THREE.BufferGeometry();
  partGeo.setAttribute("position", new THREE.BufferAttribute(partPos, 3));
  partGeo.setAttribute("color", new THREE.BufferAttribute(partCol, 3));
  const partPoints = new THREE.Points(
    partGeo,
    new THREE.PointsMaterial({
      vertexColors: true,
      size: 2.6,
      sizeAttenuation: false,
      transparent: true,
      opacity: 0.9,
      blending: THREE.AdditiveBlending,
      depthWrite: false,
    })
  );
  partPoints.frustumCulled = false;
  scene.add(partPoints);

  const particles = Array.from({ length: PART_COUNT }, () => ({
    life: 0,
    maxLife: 1,
    pos: new THREE.Vector3(0, -9999, 0),
    vel: new THREE.Vector3(),
    color: new THREE.Color(COLORS.cyan),
  }));
  let partCursor = 0;

  function spawnParticle(pos, vel, maxLife, colorHex) {
    const p = particles[partCursor];
    partCursor = (partCursor + 1) % PART_COUNT;
    p.pos.copy(pos);
    p.vel.copy(vel);
    p.life = maxLife;
    p.maxLife = maxLife;
    p.color.setHex(colorHex);
  }

  function clearParticles() {
    for (let i = 0; i < PART_COUNT; i++) {
      particles[i].life = 0;
      partPos[i * 3 + 0] = 0;
      partPos[i * 3 + 1] = -9999;
      partPos[i * 3 + 2] = 0;
    }
    partGeo.attributes.position.needsUpdate = true;
  }

  function updateParticles(dt) {
    for (let i = 0; i < PART_COUNT; i++) {
      const p = particles[i];
      if (p.life > 0) {
        p.life -= dt;
        p.pos.addScaledVector(p.vel, dt);
        const a = clamp01(p.life / p.maxLife);
        partPos[i * 3 + 0] = p.pos.x;
        partPos[i * 3 + 1] = p.pos.y;
        partPos[i * 3 + 2] = p.pos.z;
        partCol[i * 3 + 0] = p.color.r * a;
        partCol[i * 3 + 1] = p.color.g * a;
        partCol[i * 3 + 2] = p.color.b * a;
      } else {
        partPos[i * 3 + 1] = -9999;
      }
    }
    partGeo.attributes.position.needsUpdate = true;
    partGeo.attributes.color.needsUpdate = true;
  }

  /* 5.4 Pool fijo de 4 destellos cian de encaje */
  const flashes = Array.from({ length: 4 }, () => {
    const mat = new THREE.MeshBasicMaterial({
      color: COLORS.cyan,
      transparent: true,
      opacity: 0,
      side: THREE.DoubleSide,
      blending: THREE.AdditiveBlending,
      depthWrite: false,
    });
    const ring = new THREE.Mesh(new THREE.RingGeometry(0.14, 0.21, 24), mat);
    const flare = makeHaloSprite(glowTex, COLORS.cyan, 1.3, 0);
    ring.add(flare);
    ring.visible = false;
    scene.add(ring);
    return { ring, mat, flare, age: 9, duration: 0.45, maxScale: 4.0 };
  });
  let flashCursor = 0;

  function triggerFlash(worldPos, maxScale = 4.2, duration = 0.42) {
    const f = flashes[flashCursor];
    flashCursor = (flashCursor + 1) % flashes.length;
    f.ring.position.copy(worldPos);
    f.age = 0;
    f.duration = duration;
    f.maxScale = maxScale;
    f.ring.visible = true;
  }

  function clearFlashes() {
    for (const f of flashes) { f.age = 9; f.ring.visible = false; }
  }

  function updateFlashes(dt, camera) {
    for (const f of flashes) {
      if (f.age >= f.duration) { f.ring.visible = false; continue; }
      f.age += dt;
      const u = clamp01(f.age / f.duration);
      f.ring.scale.setScalar(0.5 + easeOutCubic(u) * f.maxScale);
      encarar(f.ring, camera);
      f.mat.opacity = (1 - u) * 0.92;
      f.flare.material.opacity = (1 - u) * 0.65;
    }
  }

  /* 5.5 Estela principal de la nave (28 puntos, #2CE6F5 → #7C4DFF) */
  const TRAIL_N = 28;
  const trailPos = new Float32Array(TRAIL_N * 3);
  const trailCol = new Float32Array(TRAIL_N * 3);
  for (let i = 0; i < TRAIL_N; i++) {
    const frac = i / (TRAIL_N - 1);
    tmpC.copy(C_CYAN).lerp(C_PURPLE, frac);
    const fade = 1 - frac;
    trailCol[i * 3 + 0] = tmpC.r * fade;
    trailCol[i * 3 + 1] = tmpC.g * fade;
    trailCol[i * 3 + 2] = tmpC.b * fade;
  }
  const trailGeo = new THREE.BufferGeometry();
  trailGeo.setAttribute("position", new THREE.BufferAttribute(trailPos, 3));
  trailGeo.setAttribute("color", new THREE.BufferAttribute(trailCol, 3));
  const shipTrail = new THREE.Line(
    trailGeo,
    new THREE.LineBasicMaterial({ vertexColors: true, transparent: true, opacity: 0.9, blending: THREE.AdditiveBlending, depthWrite: false })
  );
  shipTrail.frustumCulled = false;
  shipTrail.visible = false;
  scene.add(shipTrail);

  /* 5.6 Estela de llegada de pieza durante ensamblado */
  const ASM_TRAIL_N = 16;
  const asmPos = new Float32Array(ASM_TRAIL_N * 3);
  const asmCol = new Float32Array(ASM_TRAIL_N * 3);
  for (let i = 0; i < ASM_TRAIL_N; i++) {
    const frac = i / (ASM_TRAIL_N - 1);
    tmpC.copy(C_CYAN).lerp(C_AMBER, frac);
    const fade = 1 - frac;
    asmCol[i * 3 + 0] = tmpC.r * fade;
    asmCol[i * 3 + 1] = tmpC.g * fade;
    asmCol[i * 3 + 2] = tmpC.b * fade;
  }
  const asmGeo = new THREE.BufferGeometry();
  asmGeo.setAttribute("position", new THREE.BufferAttribute(asmPos, 3));
  asmGeo.setAttribute("color", new THREE.BufferAttribute(asmCol, 3));
  const asmTrail = new THREE.Line(
    asmGeo,
    new THREE.LineBasicMaterial({ vertexColors: true, transparent: true, opacity: 0.85, blending: THREE.AdditiveBlending, depthWrite: false })
  );
  asmTrail.frustumCulled = false;
  asmTrail.visible = false;
  scene.add(asmTrail);

  /* 5.7 Cápsula desacoplada + guía punteada de descenso */
  const podGeo = new THREE.OctahedronGeometry(0.14, 0);
  podGeo.scale(1.1, 0.85, 0.85);
  const pod = new THREE.Mesh(podGeo, new THREE.MeshBasicMaterial({ color: COLORS.cyan }));
  pod.add(new THREE.LineSegments(new THREE.EdgesGeometry(podGeo, 15), new THREE.LineBasicMaterial({ color: COLORS.white })));
  pod.add(makeHaloSprite(glowTex, COLORS.cyan, 0.9, 0.55));
  pod.visible = false;
  scene.add(pod);

  const guideGeo = new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(), new THREE.Vector3()]);
  const guideLine = new THREE.Line(
    guideGeo,
    new THREE.LineDashedMaterial({ color: COLORS.blue, dashSize: 0.24, gapSize: 0.16, transparent: true, opacity: 0.75 })
  );
  guideLine.frustumCulled = false;
  guideLine.visible = false;
  scene.add(guideLine);

  return {
    speedLines, speedGeo, speedMat, speedSeeds, SPEED_COUNT,
    spawnParticle, clearParticles, updateParticles,
    triggerFlash, clearFlashes, updateFlashes,
    shipTrail, trailGeo, TRAIL_N,
    asmTrail, asmGeo, ASM_TRAIL_N,
    pod, guideLine, guideGeo,
  };
}

/* ============================================================================
   6. ESCENA, CÁMARA, ESTADO GLOBAL Y DOM
   ============================================================================ */
const canvas = lienzo;
// La raíz de la referencia: MAIN_DIR_POS en el principal y PLANET_POS en el hijo.
const scene = new THREE.Group();
const S = destino.length() / PLANET_POS.length();
scene.scale.setScalar(S);
scene.quaternion.setFromUnitVectors(PLANET_POS.clone().normalize(), destino.clone().normalize());
escena.add(scene);
const _qRaiz = scene.quaternion.clone(), _qInversa = scene.quaternion.clone().invert();
const encarar = (obj, cam) => obj.quaternion.copy(_qInversa).multiply(cam.quaternion);
const aMundo = (v, out) => out.copy(v).multiplyScalar(S).applyQuaternion(_qRaiz);
const aLocal = (v, out) => out.copy(v).applyQuaternion(_qInversa).divideScalar(S);
const _vMundo = new THREE.Vector3(), _vMira = new THREE.Vector3();
// Lo que se toma prestado de la cámara y los controles de Lince, para devolverlo igual.
const prestado = {fov: camera.fov, near: camera.near, far: camera.far, up: camera.up.clone(), pos: camera.position.clone(), tgt: controls.target.clone(),
  c: Object.fromEntries(['enablePan', 'screenSpacePanning', 'minDistance', 'maxDistance', 'rotateSpeed', 'panSpeed', 'zoomSpeed', 'autoRotate'].map(k => [k, controls[k]]))};
camera.far = 40000; camera.fov = 42; camera.updateProjectionMatrix();
Object.assign(controls, {enablePan: true, screenSpacePanning: true, minDistance: 1.6 * S, maxDistance: 180 * S, rotateSpeed: 0.72, panSpeed: 0.85, zoomSpeed: 0.95, autoRotate: false});

const userCam = {
  dragging: false,
  active: false,        // true mientras el usuario manipula o espera los ~4 s de calma
  recentering: false,   // retorno rápido tras doble clic
  lastInput: -1e9,
  IDLE_MS: 4000,
  hasPrevAnchor: false,
  anchor: new THREE.Vector3(),
  prevAnchor: new THREE.Vector3(),
};
const _vAnchorDelta = new THREE.Vector3();

const alEmpezar = () => { userCam.dragging = true; userCam.active = true; userCam.recentering = false; userCam.lastInput = performance.now(); };
const alSoltar = () => { userCam.dragging = false; userCam.lastInput = performance.now(); };
const alRueda = () => { userCam.active = true; userCam.recentering = false; userCam.lastInput = performance.now(); };
const alDoble = () => { userCam.active = false; userCam.dragging = false; userCam.recentering = true; aLocal(camera.position, state.camPos); aLocal(controls.target, state.camLook); };
controls.addEventListener("start", alEmpezar);
controls.addEventListener("end", alSoltar);
canvas.addEventListener("wheel", alRueda, { passive: true });
canvas.addEventListener("dblclick", alDoble);

const glowTex = makeGlowTexture();
const mainDirector = buildMainDirector(glowTex);
// El director principal es el de verdad.

const destination = buildDestinationSystem(glowTex);
// El planeta también: el estéril del hijo ya está en la escena.

const ship = buildNaveB(glowTex);
scene.add(ship.root);

const directorLink = buildDirectorLink(scene, glowTex);
const pools = buildPools(scene, glowTex);

/* Vectores scratch reutilizables */
const _vA = new THREE.Vector3();
const _vB = new THREE.Vector3();
const _vTan = new THREE.Vector3();
const _vRight2 = new THREE.Vector3();
const _vUp2 = new THREE.Vector3();
const _vLocalOrigin = new THREE.Vector3();
const _vSparkVel = new THREE.Vector3();
const _vAntennaWorld = new THREE.Vector3();
const _qShipLaunch = new THREE.Quaternion();
const _qInvLaunch = new THREE.Quaternion();

FLIGHT_CURVE.getTangentAt(0, _vTan);
orientAlongTangent(_qShipLaunch, _vTan, 0);
_qInvLaunch.copy(_qShipLaunch).invert();

// El HUD de Lince: fase, cuenta atrás, «listo» y dos botones. Lo demás de la referencia escribe en nodos sueltos.
const suelto = () => document.createElement("div");
const ui = {
  curtain: suelto(), camBadge: suelto(), fpsBadge: suelto(), cdArc: suelto(), phaseIdx: suelto(), barFill: suelto(), timeNow: suelto(),
  cdNum: h("b", {class: "lz-num"}), cdSub: h("span", {}), phaseName: h("b", {}), phaseDetail: h("span", {}), readyText: h("b", {}),
};
ui.cdHud = h("div", {class: "lz-cuenta"}, ui.cdNum, ui.cdSub);
ui.readyHud = h("div", {class: "lz-listo"}, ui.readyText);
const boton = (texto, f) => h("button", {class: "btn peq", type: "button", text: texto, onclick: f});
const hudCaja = h("div", {class: "lz-hud", role: "region", "aria-label": "Creación del sistema"}, ui.cdHud, ui.readyHud,
  h("div", {class: "lz-pie"}, h("div", {class: "lz-fase", "aria-live": "polite"}, ui.phaseName, ui.phaseDetail),
    boton("Saltar fase", () => { const i = state.phaseIndex + 1; if (i >= PHASES.length) terminar(true); else resetSequence(PHASES[i].start); }),
    boton("Saltar todo", () => terminar(true))));
contenedor.append(hudCaja);
contenedor.classList.add("lanzando");
const CD_CIRCUMFERENCE = 2 * Math.PI * 58;

const state = {
  t: 0,
  elapsed: 0,
  phaseIndex: 0,
  reduced: false, // «Reducido» no llega aquí: Lince corta directo al sistema
  linkCut: false,
  rotorAngle: 0,
  rotorSpeed: 0,
  moonOrbitTheta: MOON_ENTER_ANGLE,
  snappedMask: 0,
  liftoffFlashed: false,
  podReleased: false,
  impactFlashed: false,
  subDetail: "",
  // Cámara cinematográfica
  camInitialized: false,
  camPos: new THREE.Vector3(),
  camLook: new THREE.Vector3(),
  camDesiredPos: new THREE.Vector3(),
  camDesiredLook: new THREE.Vector3(),
  camDesiredFov: 42,
  camDesiredBank: 0,
  camBank: 0,
  camLerpSpeed: 4.5,
  camHardCut: false,
  // Descenso de cápsula
  podStartPos: new THREE.Vector3(),
  podEndPos: new THREE.Vector3(),
};

function getPhaseAt(t) {
  for (let i = 0; i < PHASES.length; i++) {
    if (t < PHASES[i].end || i === PHASES.length - 1) {
      const p = PHASES[i];
      return { index: i, phase: p, u: clamp01((t - p.start) / p.duration) };
    }
  }
  return { index: 0, phase: PHASES[0], u: 0 };
}

function resetSequence(targetTime = 0) {
  state.t = targetTime;
  state.snappedMask = 0;
  state.liftoffFlashed = false;
  state.podReleased = false;
  state.impactFlashed = false;
  state.camInitialized = false;
  state.camBank = 0;
  userCam.active = false;
  userCam.dragging = false;
  userCam.recentering = false;
  userCam.hasPrevAnchor = false;
  state.moonOrbitTheta = MOON_ENTER_ANGLE;
  state.subDetail = "";
  pools.clearParticles();
  pools.clearFlashes();
  pools.shipTrail.visible = false;
  pools.asmTrail.visible = false;
  pools.speedLines.visible = false;
  pools.pod.visible = false;
  pools.guideLine.visible = false;
  directorLink.hide();
  destination.setDormant();
  ship.flame.visible = false;
  ship.flameHalo.visible = false;
  ship.retroGroup.visible = false;
  ship.setAntennaBlink(false, 0, false);
  ship.shakeGroup.position.set(0, 0, 0);

  const { index } = getPhaseAt(targetTime);
  state.phaseIndex = index;
  if (index >= 2) state.snappedMask = (1 << ASSEMBLY_STEPS.length) - 1;
  if (index >= 4) state.liftoffFlashed = true;
  if (index >= 6) {
    state.podReleased = true;
    state.impactFlashed = true;
    state.moonOrbitTheta = MOON_ENTER_ANGLE + (PHASES[5].duration - T_RETRO) * MOON_ORBIT_W;
  }
}
/* ============================================================================
   7. FUNCIONES POR FASE (reutilizables en Lince)
   ============================================================================ */

/** FASE 1 — Director principal centrado con jaulas, halo y agentes orbitando */
function updatePhaseDirector(u) {
  ship.root.visible = false;
  ship.setAllAssembled(false);
  ship.setAmberMode(false);
  ship.setAntennaBlink(false, 0, false);
  destination.setDormant();
  directorLink.hide();
  pools.shipTrail.visible = false;
  pools.asmTrail.visible = false;
  pools.speedLines.visible = false;
  pools.pod.visible = false;
  pools.guideLine.visible = false;

  state.rotorSpeed = 0;
  state.subDetail = "";

  if (state.reduced) {
    state.camDesiredPos.set(3.2, 5.2, 16.5);
    state.camDesiredLook.set(0.8, 0.2, 0);
    state.camDesiredFov = 42;
    state.camDesiredBank = 0;
    state.camHardCut = true;
  } else {
    const e = easeInOutQuad(u);
    const angle = -0.35 + e * 0.55;
    const dist = 14.5 - e * 2.8;
    state.camDesiredPos.set(
      Math.sin(angle) * dist + e * 2.6,
      3.8 - e * 0.9,
      Math.cos(angle) * dist + e * 0.8
    );
    state.camDesiredLook.set(e * 3.0, e * 0.4, e * 0.6);
    state.camDesiredFov = 42;
    state.camDesiredBank = 0;
    state.camLerpSpeed = 3.8;
    state.camHardCut = false;
  }
}

/** FASE 2 — Armado del cohete pieza a pieza junto al Director principal */
function updatePhaseAssembly(u) {
  ship.root.visible = true;
  ship.root.position.copy(LAUNCH_POS);
  ship.root.quaternion.copy(_qShipLaunch);
  ship.shakeGroup.position.set(0, 0, 0);
  ship.capAttached.visible = true;
  ship.flame.visible = false;
  ship.flameHalo.visible = false;
  ship.retroGroup.visible = false;
  ship.setAmberMode(false);
  ship.setAntennaBlink(false, 0, false);
  destination.setDormant();
  directorLink.hide();
  pools.shipTrail.visible = false;
  pools.speedLines.visible = false;
  pools.pod.visible = false;
  pools.guideLine.visible = false;

  state.rotorSpeed = 0;
  state.rotorAngle = 0;
  ship.rotor.rotation.x = 0;

  _vLocalOrigin.copy(MAIN_DIR_POS).sub(LAUNCH_POS).applyQuaternion(_qInvLaunch);

  const phaseSec = u * PHASES[1].duration;
  const stepStride = 0.80;
  const stepDur = 1.18;
  let activeFlyingIdx = -1;
  let activeFlyingP = 0;
  let currentLabel = ASSEMBLY_STEPS[ASSEMBLY_STEPS.length - 1].label;

  for (let i = 0; i < ASSEMBLY_STEPS.length; i++) {
    const step = ASSEMBLY_STEPS[i];
    const part = ship.parts[step.key];
    const p = (phaseSec - i * stepStride) / stepDur;

    if (p <= 0) {
      ship.setPartStyle(part, false, 0, 0);
      continue;
    }

    currentLabel = step.label;
    const clampedP = clamp01(p);

    if (state.reduced) {
      part.group.position.set(0, 0, 0);
      part.group.rotation.set(0, 0, 0);
      part.group.scale.setScalar(1);
      ship.setPartStyle(part, true, smoothstep(0.0, 0.55, clampedP), smoothstep(0.50, 0.92, clampedP));
      continue;
    }

    const flyU = clamp01(clampedP / 0.46);
    const flyE = easeOutCubic(flyU);

    if (flyU < 1) {
      activeFlyingIdx = i;
      activeFlyingP = flyU;
      const arcLift = Math.sin(flyU * Math.PI) * 1.15;
      part.group.position.set(
        _vLocalOrigin.x * (1 - flyE),
        _vLocalOrigin.y * (1 - flyE) + arcLift,
        _vLocalOrigin.z * (1 - flyE) + Math.sin(flyU * Math.PI) * ((i % 2 === 0 ? 1 : -1) * 0.65)
      );
      part.group.scale.setScalar(0.28 + 0.72 * flyE);
      part.group.rotation.set((1 - flyE) * 0.45, (1 - flyE) * 0.5, 0);
    } else {
      part.group.position.set(0, 0, 0);
      part.group.scale.setScalar(1);
      part.group.rotation.set(0, 0, 0);

      const bit = 1 << i;
      if ((state.snappedMask & bit) === 0) {
        state.snappedMask |= bit;
        _vA.copy(part.anchor).applyQuaternion(_qShipLaunch).add(LAUNCH_POS);
        pools.triggerFlash(_vA, 2.8, 0.36);
        for (let k = 0; k < 5; k++) {
          const ang = (k / 5) * Math.PI * 2 + i;
          _vSparkVel.set(Math.cos(ang) * 1.6, Math.sin(ang) * 1.6, (k - 2) * 0.55);
          pools.spawnParticle(_vA, _vSparkVel, 0.42, COLORS.cyan);
        }
      }
    }

    ship.setPartStyle(part, true, smoothstep(0.18, 0.76, clampedP), smoothstep(0.72, 1.00, clampedP));
  }

  state.subDetail = phaseSec > 7.7 ? "Ensamblaje completo · verificación nominal" : currentLabel;

  if (activeFlyingIdx >= 0 && !state.reduced) {
    pools.asmTrail.visible = true;
    const arr = pools.asmGeo.attributes.position.array;
    const signZ = activeFlyingIdx % 2 === 0 ? 1 : -1;
    for (let k = 0; k < pools.ASM_TRAIL_N; k++) {
      const sampleU = Math.max(0, activeFlyingP - k * 0.032);
      const e = easeOutCubic(sampleU);
      const lift = Math.sin(sampleU * Math.PI) * 1.15;
      _vA.set(
        _vLocalOrigin.x * (1 - e),
        _vLocalOrigin.y * (1 - e) + lift,
        _vLocalOrigin.z * (1 - e) + Math.sin(sampleU * Math.PI) * signZ * 0.65
      );
      _vA.applyQuaternion(_qShipLaunch).add(LAUNCH_POS);
      arr[k * 3 + 0] = _vA.x;
      arr[k * 3 + 1] = _vA.y;
      arr[k * 3 + 2] = _vA.z;
    }
    pools.asmGeo.attributes.position.needsUpdate = true;
  } else {
    pools.asmTrail.visible = false;
  }

  if (state.reduced) {
    state.camDesiredPos.set(LAUNCH_POS.x + 2.6, LAUNCH_POS.y + 1.9, LAUNCH_POS.z + 4.4);
    state.camDesiredLook.copy(LAUNCH_POS);
    state.camDesiredFov = 40;
    state.camDesiredBank = 0;
    state.camHardCut = true;
  } else {
    const orbitAng = 0.52 + u * 1.45;
    const radius = 4.65;
    state.camDesiredPos.set(
      LAUNCH_POS.x + Math.sin(orbitAng) * radius,
      LAUNCH_POS.y + 1.45 + Math.sin(u * Math.PI) * 0.55,
      LAUNCH_POS.z + Math.cos(orbitAng) * radius
    );
    state.camDesiredLook.set(LAUNCH_POS.x - 0.35, LAUNCH_POS.y, LAUNCH_POS.z - 0.1);
    state.camDesiredFov = 40;
    state.camDesiredBank = 0;
    state.camLerpSpeed = 3.2;
    state.camHardCut = false;
  }
}

/** FASE 3 — Cuenta regresiva 10 → 0 */
function updatePhaseCountdown(u, dt) {
  ship.root.visible = true;
  ship.setAllAssembled(true);
  ship.root.position.copy(LAUNCH_POS);
  ship.root.quaternion.copy(_qShipLaunch);
  ship.capAttached.visible = true;
  ship.retroGroup.visible = false;
  ship.setAmberMode(false);
  ship.setAntennaBlink(false, 0, false);
  destination.setDormant();
  directorLink.hide();
  pools.asmTrail.visible = false;
  pools.shipTrail.visible = false;
  pools.speedLines.visible = false;

  state.rotorSpeed = state.reduced ? 0.6 : easeInQuad(u) * 2.65;
  state.rotorAngle += dt * state.rotorSpeed;
  ship.rotor.rotation.x = state.rotorAngle;

  const ign = smoothstep(0.38, 1.0, u);
  const flicker = 0.72 + 0.28 * Math.sin(state.elapsed * 42);
  ship.flame.visible = ign > 0.02;
  ship.flameHalo.visible = ign > 0.02 && !state.reduced;
  if (ship.flame.visible) {
    ship.flame.scale.set(0.28 + 0.72 * ign, 0.55 + 0.45 * ign, 0.55 + 0.45 * ign);
    ship.flameMat.opacity = ign * 0.75 * flicker;
    ship.flameHalo.scale.set(0.35 + 0.65 * ign, 0.55 + 0.45 * ign, 0.55 + 0.45 * ign);
    ship.flameHaloMat.opacity = ign * 0.20 * flicker;
  }

  const vib = state.reduced ? 0 : smoothstep(0.55, 1.0, u) * 0.022;
  if (vib > 0) {
    ship.shakeGroup.position.set(
      Math.sin(state.elapsed * 67) * vib,
      Math.cos(state.elapsed * 83) * vib,
      Math.sin(state.elapsed * 59) * vib
    );
    if (Math.random() < ign * 0.45) {
      _vA.set(-0.98, 0, 0).applyQuaternion(_qShipLaunch).add(LAUNCH_POS);
      FLIGHT_CURVE.getTangentAt(0, _vTan);
      _vSparkVel.copy(_vTan).multiplyScalar(-3.8).addScaledVector(_worldUp, (Math.random() - 0.5) * 0.8);
      pools.spawnParticle(_vA, _vSparkVel, 0.35, COLORS.cyan);
    }
  } else {
    ship.shakeGroup.position.set(0, 0, 0);
  }

  const secLeft = Math.max(1, 10 - Math.floor(u * 10));
  state.subDetail = `T-${String(secLeft).padStart(2, "0")} · rotor ${(state.rotorSpeed / 2.65 * 100).toFixed(0)}%`;

  if (state.reduced) {
    state.camDesiredPos.set(LAUNCH_POS.x - 2.4, LAUNCH_POS.y + 1.8, LAUNCH_POS.z + 4.2);
    state.camDesiredLook.copy(LAUNCH_POS);
    state.camDesiredFov = 40;
    state.camDesiredBank = 0;
    state.camHardCut = true;
  } else {
    FLIGHT_CURVE.getTangentAt(0, _vTan);
    _vRight2.crossVectors(_vTan, _worldUp).normalize();
    _vUp2.crossVectors(_vRight2, _vTan).normalize();

    const sweep = easeInOutQuad(u);
    state.camDesiredPos.copy(LAUNCH_POS)
      .addScaledVector(_vTan, -(3.2 + sweep * 1.4))
      .addScaledVector(_vUp2, 1.45 + sweep * 0.25)
      .addScaledVector(_vRight2, (1 - sweep) * 3.1 - sweep * 1.1);

    const camShake = smoothstep(0.7, 1.0, u) * 0.035;
    if (camShake > 0) {
      state.camDesiredPos.x += Math.sin(state.elapsed * 53) * camShake;
      state.camDesiredPos.y += Math.cos(state.elapsed * 61) * camShake;
    }

    state.camDesiredLook.copy(LAUNCH_POS).addScaledVector(_vTan, 0.9 * sweep);
    state.camDesiredFov = 40 + sweep * 3;
    state.camDesiredBank = 0;
    state.camLerpSpeed = 3.6;
    state.camHardCut = false;
  }
}

function updateFlightFX(s, vNorm, forward, up, right, dt) {
  if (!state.reduced && vNorm > 0.02) {
    pools.shipTrail.visible = true;
    const arr = pools.trailGeo.attributes.position.array;
    const span = 0.0026 * (0.35 + 0.65 * vNorm);
    for (let i = 0; i < pools.TRAIL_N; i++) {
      const si = Math.max(0, s - i * span);
      FLIGHT_CURVE.getPointAt(si, _vA);
      if (i === 0) _vA.addScaledVector(forward, -0.95);
      arr[i * 3 + 0] = _vA.x;
      arr[i * 3 + 1] = _vA.y;
      arr[i * 3 + 2] = _vA.z;
    }
    pools.trailGeo.attributes.position.needsUpdate = true;
  } else {
    pools.shipTrail.visible = false;
  }

  if (!state.reduced && vNorm > 0.12) {
    pools.speedLines.visible = true;
    pools.speedMat.opacity = clamp01(vNorm * 0.55);
    const arr = pools.speedGeo.attributes.position.array;
    const travelRate = 1.65 * vNorm;
    for (let i = 0; i < pools.SPEED_COUNT; i++) {
      const sd = pools.speedSeeds[i];
      const zCycle = (sd.phase - state.elapsed * travelRate) % 1;
      const frac = zCycle < 0 ? zCycle + 1 : zCycle;
      const along = -6 + frac * 24;
      _vA.copy(ship.root.position)
        .addScaledVector(forward, along)
        .addScaledVector(right, Math.cos(sd.angle) * sd.radius)
        .addScaledVector(up, Math.sin(sd.angle) * sd.radius);
      _vB.copy(_vA).addScaledVector(forward, -(sd.len * (0.4 + 1.4 * vNorm)));
      arr[i * 6 + 0] = _vA.x; arr[i * 6 + 1] = _vA.y; arr[i * 6 + 2] = _vA.z;
      arr[i * 6 + 3] = _vB.x; arr[i * 6 + 4] = _vB.y; arr[i * 6 + 5] = _vB.z;
    }
    pools.speedGeo.attributes.position.needsUpdate = true;
  } else {
    pools.speedLines.visible = false;
  }

  if (!state.reduced && vNorm > 0.05 && dt > 0 && Math.random() < 0.5 + 0.5 * vNorm) {
    _vA.copy(ship.root.position).addScaledVector(forward, -1.08);
    _vSparkVel.copy(forward).multiplyScalar(-(5.5 + 4.5 * vNorm))
      .addScaledVector(right, (Math.random() - 0.5) * 1.1)
      .addScaledVector(up, (Math.random() - 0.5) * 1.1);
    pools.spawnParticle(_vA, _vSparkVel, 0.42, Math.random() < 0.7 ? COLORS.cyan : COLORS.purple);
  }
}

/** FASE 4 — Despegue en 0 y transición a cámara de persecución 3D */
function updatePhaseLiftoff(u, dt) {
  const { s, vNorm } = evalFlightProfile(u * T_LIFTOFF);

  ship.root.visible = true;
  ship.setAllAssembled(true);
  ship.shakeGroup.position.set(0, 0, 0);
  ship.capAttached.visible = true;
  ship.retroGroup.visible = false;
  ship.setAmberMode(false);
  ship.setAntennaBlink(false, 0, false);
  destination.setDormant();
  directorLink.hide();

  FLIGHT_CURVE.getPointAt(s, ship.root.position);
  FLIGHT_CURVE.getTangentAt(s, _vTan);
  const bank = state.reduced ? 0 : Math.sin(u * Math.PI) * 0.14;
  orientAlongTangent(ship.root.quaternion, _vTan, bank);

  if (!state.liftoffFlashed) {
    state.liftoffFlashed = true;
    _vA.copy(ship.root.position).addScaledVector(_vTan, -0.95);
    pools.triggerFlash(_vA, 5.2, 0.55);
  }

  state.rotorSpeed = state.reduced ? 0.8 : 2.65 + 0.35 * vNorm;
  state.rotorAngle += dt * state.rotorSpeed;
  ship.rotor.rotation.x = state.rotorAngle;

  const pulse = 0.78 + 0.22 * Math.sin(state.elapsed * 46);
  ship.flame.visible = true;
  ship.flameHalo.visible = !state.reduced;
  const fLen = 1.05 + 0.85 * vNorm;
  ship.flame.scale.set(fLen * pulse, 1.1, 1.1);
  ship.flameMat.opacity = 0.92;
  ship.flameHalo.scale.set(fLen * 1.2 * pulse, 1.25, 1.25);
  ship.flameHaloMat.opacity = 0.28 * pulse;

  _vRight2.crossVectors(_vTan, _worldUp).normalize();
  _vUp2.crossVectors(_vRight2, _vTan).normalize();
  updateFlightFX(s, vNorm, _vTan, _vUp2, _vRight2, dt);

  state.subDetail = `Aceleración · ${(vNorm * 100).toFixed(0)}% empuje`;

  if (state.reduced) {
    state.camDesiredPos.set(LAUNCH_POS.x - 4.5, LAUNCH_POS.y + 4.2, LAUNCH_POS.z + 11.5);
    state.camDesiredLook.copy(ship.root.position);
    state.camDesiredFov = 44;
    state.camDesiredBank = 0;
    state.camHardCut = true;
  } else {
    state.camDesiredPos.copy(ship.root.position)
      .addScaledVector(_vTan, -(4.6 - u * 0.4))
      .addScaledVector(_vUp2, 1.48 - u * 0.12)
      .addScaledVector(_vRight2, -1.05 + u * 0.35);
    state.camDesiredLook.copy(ship.root.position).addScaledVector(_vTan, 3.2);
    state.camDesiredFov = 43 + vNorm * 7;
    state.camDesiredBank = bank * 0.55;
    state.camLerpSpeed = 4.6;
    state.camHardCut = false;
  }
}

/** FASE 5 — Viaje hacia el planeta virgen lejano */
function updatePhaseCruise(u, dt) {
  const { s, vNorm } = evalFlightProfile(T_LIFTOFF + u * T_CRUISE);

  ship.root.visible = true;
  ship.setAllAssembled(true);
  ship.shakeGroup.position.set(0, 0, 0);
  ship.capAttached.visible = true;
  ship.retroGroup.visible = false;
  ship.setAmberMode(false);
  ship.setAntennaBlink(false, 0, false);
  destination.setDormant();
  directorLink.hide();

  FLIGHT_CURVE.getPointAt(s, ship.root.position);
  FLIGHT_CURVE.getTangentAt(s, _vTan);
  const bank = state.reduced ? 0 : Math.sin(u * Math.PI * 1.4) * 0.10;
  orientAlongTangent(ship.root.quaternion, _vTan, bank);

  state.rotorSpeed = state.reduced ? 0.8 : 2.95;
  state.rotorAngle += dt * state.rotorSpeed;
  ship.rotor.rotation.x = state.rotorAngle;

  const pulse = 0.8 + 0.2 * Math.sin(state.elapsed * 52);
  ship.flame.visible = true;
  ship.flameHalo.visible = !state.reduced;
  ship.flame.scale.set(1.75 * pulse, 1.05, 1.05);
  ship.flameMat.opacity = 0.88;
  ship.flameHalo.scale.set(2.0 * pulse, 1.2, 1.2);
  ship.flameHaloMat.opacity = 0.26 * pulse;

  _vRight2.crossVectors(_vTan, _worldUp).normalize();
  _vUp2.crossVectors(_vRight2, _vTan).normalize();
  updateFlightFX(s, vNorm, _vTan, _vUp2, _vRight2, dt);

  state.subDetail = `Distancia al planeta virgen · ${ship.root.position.distanceTo(PLANET_POS).toFixed(0)} u`;

  if (state.reduced) {
    // Plano amplio fijo viendo la nave cruzar la travesía larga hacia el planeta virgen
    state.camDesiredPos.set(132.0, 34.0, 38.0);
    state.camDesiredLook.set(138.0, 10.0, -50.0);
    state.camDesiredFov = 48;
    state.camDesiredBank = 0;
    state.camHardCut = true;
  } else {
    state.camDesiredPos.copy(ship.root.position)
      .addScaledVector(_vTan, -(4.2 + Math.sin(u * Math.PI) * 0.4))
      .addScaledVector(_vUp2, 1.35 + u * 0.25)
      .addScaledVector(_vRight2, -0.7 + easeInOutQuad(u) * 1.9);

    _vA.copy(ship.root.position).addScaledVector(_vTan, 4.5);
    state.camDesiredLook.copy(_vA).lerp(PLANET_POS, smoothstep(0.35, 0.95, u) * 0.48);
    state.camDesiredFov = 50 - smoothstep(0.6, 1.0, u) * 5;
    state.camDesiredBank = bank * 0.45;
    state.camLerpSpeed = 4.2;
    state.camHardCut = false;
  }
}

/** Posiciona la nave en su órbita lunar baja e inclinada alrededor del planeta */
function placeShipOnMoonOrbit(dt) {
  const omega = state.reduced ? MOON_ORBIT_W * 0.35 : MOON_ORBIT_W;
  state.moonOrbitTheta += dt * omega;
  evalMoonOrbit(state.moonOrbitTheta, ship.root.position, _vTan);
  // Ligera inclinación natural hacia el planeta
  orientAlongTangent(ship.root.quaternion, _vTan, 0.12);
}

/** FASE 6 — Llegada: retrofreno, captura en órbita lunar, descenso de cápsula y encendido */
function updatePhaseArrival(u, dt) {
  const phaseSec = u * PHASES[5].duration; // 0 .. 5.5 s
  const retroEnd = T_RETRO;                // 1.8 s
  const dropEnd  = 4.2;                    // 1.8 .. 4.2 s

  ship.root.visible = true;
  ship.setAllAssembled(true);
  ship.shakeGroup.position.set(0, 0, 0);
  pools.speedLines.visible = false;

  if (phaseSec <= retroEnd) {
    /* 6a. Retrofreno frontal hasta entrar tangente en la órbita lunar */
    const { s, vNorm } = evalFlightProfile(T_LIFTOFF + T_CRUISE + phaseSec);
    const retroU = phaseSec / retroEnd;

    FLIGHT_CURVE.getPointAt(s, ship.root.position);
    FLIGHT_CURVE.getTangentAt(s, _vTan);
    orientAlongTangent(ship.root.quaternion, _vTan, 0.12 * retroU);
    state.moonOrbitTheta = MOON_ENTER_ANGLE;

    ship.capAttached.visible = true;
    ship.flame.visible = false;
    ship.flameHalo.visible = false;
    ship.retroGroup.visible = !state.reduced && retroU < 0.94;
    if (ship.retroGroup.visible) {
      const rp = (0.7 + 0.3 * Math.sin(state.elapsed * 55)) * Math.sin(retroU * Math.PI);
      ship.retroGroup.scale.set(0.6 + 0.9 * rp, 1, 1);
      ship.retroMat.opacity = 0.9 * clamp01(rp * 1.4);
    }

    state.rotorSpeed = state.reduced ? 0.5 : THREE.MathUtils.lerp(2.95, 0.82, easeOutCubic(retroU));
    state.rotorAngle += dt * state.rotorSpeed;
    ship.rotor.rotation.x = state.rotorAngle;

    _vRight2.crossVectors(_vTan, _worldUp).normalize();
    _vUp2.crossVectors(_vRight2, _vTan).normalize();
    updateFlightFX(s, vNorm * 0.5, _vTan, _vUp2, _vRight2, 0);

    ship.setAmberMode(false);
    ship.setAntennaBlink(false, 0, false);
    destination.setDormant();
    directorLink.hide();
    pools.pod.visible = false;
    pools.guideLine.visible = false;
    state.subDetail = "Retrofreno frontal · inserción en órbita lunar";
  } else {
    /* 6b & 6c. Nave ya en órbita baja como una luna + descenso de cápsula + pulso en superficie */
    pools.shipTrail.visible = false;
    ship.flame.visible = false;
    ship.flameHalo.visible = false;
    ship.retroGroup.visible = false;

    placeShipOnMoonOrbit(dt);

    state.rotorSpeed = state.reduced ? 0.42 : 0.82;
    state.rotorAngle += dt * state.rotorSpeed;
    ship.rotor.rotation.x = state.rotorAngle;

    // Mostrar traza fina de la órbita lunar
    const trackFade = smoothstep(retroEnd, retroEnd + 0.6, phaseSec);
    destination.moonTrack.visible = true;
    destination.moonTrackMat.color.setHex(state.linkCut ? COLORS.amber : COLORS.cyan);
    destination.moonTrackMat.opacity = 0.28 * trackFade;

    // Capturar punto de separación al iniciar descenso
    if (!state.podReleased) {
      state.podReleased = true;
      state.podStartPos.set(0.50, 0, 0).applyQuaternion(ship.root.quaternion).add(ship.root.position);
      _vA.copy(state.podStartPos).sub(PLANET_POS).normalize();
      state.podEndPos.copy(PLANET_POS).addScaledVector(_vA, PLANET_RADIUS);
      pools.triggerFlash(state.podStartPos, 2.2, 0.35);
    }
    ship.capAttached.visible = false;

    if (phaseSec <= dropEnd) {
      const dropU = clamp01((phaseSec - retroEnd) / (dropEnd - retroEnd));
      const e = easeInOutQuad(dropU);
      pools.pod.visible = true;
      pools.pod.position.lerpVectors(state.podStartPos, state.podEndPos, e);
      pools.pod.rotation.y = state.elapsed * 2.2;
      pools.pod.rotation.x = state.elapsed * 1.4;

      pools.guideLine.visible = true;
      const ga = pools.guideGeo.attributes.position.array;
      ga[0] = state.podStartPos.x; ga[1] = state.podStartPos.y; ga[2] = state.podStartPos.z;
      ga[3] = pools.pod.position.x; ga[4] = pools.pod.position.y; ga[5] = pools.pod.position.z;
      pools.guideGeo.attributes.position.needsUpdate = true;
      pools.guideLine.computeLineDistances();

      destination.planetMat.color.copy(C_VIRGIN);
      destination.wireMat.color.copy(C_VIRGIN_WIRE);
      destination.wireMat.opacity = 0.38;
      destination.innerMat.opacity = 0;
      destination.cage1.visible = destination.cage2.visible = false;
      destination.halo.material.opacity = 0;
      for (const pr of destination.pulseRings) pr.ring.visible = false;
      directorLink.hide();
      ship.setAmberMode(state.linkCut);
      ship.setAntennaBlink(false, 0, state.linkCut);
      state.subDetail = `Nave en órbita lunar · cápsula descendiendo ${(dropU * 100).toFixed(0)}%`;
    } else {
      /* 6c. Contacto en superficie: pulsos concéntricos, encendido del planeta e inicio de enlace */
      const impactU = clamp01((phaseSec - dropEnd) / (PHASES[5].duration - dropEnd));
      pools.pod.visible = false;
      pools.guideLine.visible = false;

      if (!state.impactFlashed) {
        state.impactFlashed = true;
        pools.triggerFlash(state.podEndPos, 5.0, 0.55);
        if (!state.reduced) {
          for (let k = 0; k < 14; k++) {
            const a = (k / 14) * Math.PI * 2;
            _vSparkVel.set(Math.cos(a) * 2.6, 1.4 + (k % 3) * 0.6, Math.sin(a) * 2.6);
            pools.spawnParticle(state.podEndPos, _vSparkVel, 0.75, k % 2 === 0 ? COLORS.cyan : COLORS.blue);
          }
        }
      }

      const lit = easeOutCubic(impactU);
      destination.planetMat.color.copy(C_VIRGIN).lerp(C_BLUE, lit);
      destination.wireMat.color.copy(C_VIRGIN_WIRE).lerp(C_CYAN, lit);
      destination.wireMat.opacity = 0.38 + 0.24 * lit;
      destination.innerMat.opacity = lit * 0.75;
      destination.halo.material.opacity = lit * 0.52;
      destination.halo.scale.setScalar(4.8 + lit * 5.6);

      destination.pulseRings.forEach((pr, k) => {
        const pu = clamp01((impactU - k * 0.18) / 0.75);
        const show = pu > 0 && pu < 1 && (!state.reduced || k === 0);
        pr.ring.visible = show;
        if (show) {
          encarar(pr.ring, camera);
          pr.ring.scale.setScalar(1 + easeOutCubic(pu) * 3.1);
          pr.mat.opacity = (1 - pu) * 0.9;
        }
      });

      // El enlace con el Director principal despierta al encenderse el planeta
      ship.setAmberMode(state.linkCut);
      _vAntennaWorld.set(1.04, 0, 0).applyQuaternion(ship.root.quaternion).add(ship.root.position);
      const blink = directorLink.update(_vAntennaWorld, smoothstep(0.35, 1.0, impactU), state.elapsed, state.linkCut, state.reduced, camera);
      ship.setAntennaBlink(impactU > 0.35, blink, state.linkCut);

      state.subDetail = "Superficie activada · enlazando con Director principal";
    }
  }

  // Cámara encuadra la captura orbital, la cápsula descendiendo y el planeta sin oclusiones
  if (state.reduced) {
    state.camDesiredPos.set(PLANET_POS.x + 2.5, PLANET_POS.y + 4.4, PLANET_POS.z + 10.8);
    state.camDesiredLook.copy(PLANET_POS);
    state.camDesiredFov = 42;
    state.camDesiredBank = 0;
    state.camHardCut = true;
  } else {
    const orbitA = u * 0.85;
    state.camDesiredPos.set(
      PLANET_POS.x + 1.2 + Math.sin(orbitA) * 9.5,
      PLANET_POS.y + 3.8 + u * 0.4,
      PLANET_POS.z + 10.6 - u * 4.2
    );
    state.camDesiredLook.copy(PLANET_POS).lerp(ship.root.position, 0.22 * (1 - u));
    state.camDesiredFov = 42;
    state.camDesiredBank = 0;
    state.camLerpSpeed = 3.1;
    state.camHardCut = false;
  }
}

/** FASE 7 — Nacimiento del Director hijo + nave-luna de enlace + 3 subagentes trazando órbitas */
function updatePhaseBirth(u, dt) {
  ship.root.visible = true;
  ship.setAllAssembled(true);
  ship.capAttached.visible = false;
  ship.flame.visible = false;
  ship.flameHalo.visible = false;
  ship.retroGroup.visible = false;
  pools.shipTrail.visible = false;
  pools.speedLines.visible = false;
  pools.pod.visible = false;
  pools.guideLine.visible = false;

  // La nave-luna continúa orbitando muy cerca del nuevo planeta, con rotor lento
  placeShipOnMoonOrbit(dt);
  state.rotorSpeed = state.reduced ? 0.35 : 0.72;
  state.rotorAngle += dt * state.rotorSpeed;
  ship.rotor.rotation.x = state.rotorAngle;

  // Color ámbar en nave y traza si el enlace fue cortado
  ship.setAmberMode(state.linkCut);
  destination.moonTrack.visible = true;
  destination.moonTrackMat.color.setHex(state.linkCut ? COLORS.amber : COLORS.cyan);
  destination.moonTrackMat.opacity = state.linkCut ? 0.42 : 0.30;

  // Enlace vivo nave-luna ↔ Director principal (línea punteada, pulso cian→morado, paquetes bidireccionales)
  _vAntennaWorld.set(1.04, 0, 0).applyQuaternion(ship.root.quaternion).add(ship.root.position);
  const blink = directorLink.update(_vAntennaWorld, 1.0, state.elapsed, state.linkCut, state.reduced, camera);
  ship.setAntennaBlink(true, blink, state.linkCut);

  // Núcleo del Director hijo + 2 jaulas + halo
  const bloom = easeOutCubic(clamp01(u / 0.26));
  destination.planetMat.color.copy(C_BLUE);
  destination.wireMat.color.copy(C_CYAN);
  destination.wireMat.opacity = 0.20 * (1 - bloom * 0.5);
  destination.innerMat.opacity = 0.78 + 0.14 * Math.sin(state.elapsed * 3.0);

  destination.cage1.visible = true;
  destination.cage2.visible = true;
  destination.cage1.scale.setScalar(0.38 + 0.62 * bloom);
  destination.cage2.scale.setScalar(0.32 + 0.68 * bloom);
  destination.cage1Mat.opacity = 0.36 * bloom;
  destination.cage2Mat.opacity = 0.18 * bloom;
  destination.cage1.rotation.y = state.elapsed * 0.26;
  destination.cage1.rotation.x = state.elapsed * 0.12;
  destination.cage2.rotation.y = -state.elapsed * 0.16;

  destination.halo.material.opacity = 0.54 + 0.24 * bloom;
  destination.halo.scale.setScalar((10.4 + 1.4 * bloom) * (1 + 0.035 * Math.sin(state.elapsed * 2.6)));
  for (const pr of destination.pulseRings) pr.ring.visible = false;

  // 3 subagentes deslizan a sus órbitas exteriores (4.8, 6.1, 7.4) dibujándolas como compás
  let readyCount = 0;
  for (let i = 0; i < destination.subagents.length; i++) {
    const s = destination.subagents[i];
    const localU = clamp01((u - s.startU) / 0.40);
    if (localU <= 0) {
      s.orb.visible = false;
      s.orbitLine.visible = false;
      s.orbitGeo.setDrawRange(0, 0);
      continue;
    }

    s.orb.visible = true;
    s.orbitLine.visible = true;

    const slideU = clamp01(localU / 0.24);
    const curR = easeOutCubic(slideU) * s.r;
    s.orb.scale.setScalar(0.25 + 0.75 * slideU);

    const drawU = clamp01((localU - 0.22) / 0.72);
    const drawE = easeInOutQuad(drawU);
    s.orbitGeo.setDrawRange(0, Math.floor((s.ORBIT_SEGS + 1) * drawE));

    let angle;
    if (drawU < 1) {
      angle = s.th0 + drawE * Math.PI * 2;
      s.orbitMat.opacity = 0.62;
    } else {
      readyCount++;
      const settleT = Math.max(0, (u - (s.startU + 0.40)) * PHASES[6].duration);
      angle = s.th0 + Math.PI * 2 + settleT * s.w;
      s.orbitMat.opacity = 0.40;
    }

    s.orb.position.set(Math.cos(angle) * curR, 0, Math.sin(angle) * curR);
  }

  if (state.linkCut) {
    state.subDetail = "Enlace cortado · nave-luna en espera (ámbar)";
  } else if (readyCount === 3) {
    state.subDetail = "Nave-luna enlazada al Director principal · tráfico activo";
  } else {
    state.subDetail = `Desplegando subagentes · ${readyCount}/3 órbitas trazadas`;
  }

  // Cámara se aleja para encuadrar el sistema hijo completo + la línea de enlace hacia el Director principal lejano (izquierda superior)
  if (state.reduced) {
    state.camDesiredPos.set(PLANET_POS.x + 15.6, PLANET_POS.y + 4.8, PLANET_POS.z + 3.6);
    state.camDesiredLook.set(PLANET_POS.x - 1.6, PLANET_POS.y + 0.2, PLANET_POS.z + 0.2);
    state.camDesiredFov = 42;
    state.camDesiredBank = 0;
    state.camHardCut = true;
  } else {
    const pull = easeInOutQuad(clamp01(u / 0.55));
    const sway = Math.sin(u * Math.PI) * 1.4;
    state.camDesiredPos.set(
      PLANET_POS.x + 10.2 + pull * 6.2,
      PLANET_POS.y + 3.3 + pull * 1.9,
      PLANET_POS.z + 6.4 - pull * 2.8 + sway
    );
    state.camDesiredLook.set(
      PLANET_POS.x - 1.8 * pull,
      PLANET_POS.y + 0.3 * pull,
      PLANET_POS.z + 0.2 * pull
    );
    state.camDesiredFov = 42;
    state.camDesiredBank = 0;
    state.camLerpSpeed = 2.6;
    state.camHardCut = false;
  }
}

/* ============================================================================
   8. ACTUALIZACIÓN DE CÁMARA (AUTO + ORBITCONTROLS LIBRE CON RETORNO A 4 s) Y HUD
   ============================================================================ */
function syncPhaseAnchor(phaseId) {
  if (phaseId === "director") userCam.anchor.copy(MAIN_DIR_POS);
  else if (phaseId === "assembly" || phaseId === "countdown") userCam.anchor.copy(LAUNCH_POS);
  else if (phaseId === "liftoff" || phaseId === "cruise") userCam.anchor.copy(ship.root.position);
  else userCam.anchor.copy(PLANET_POS);
}

function updateCamera(dt, now, phaseId) {
  syncPhaseAnchor(phaseId);

  // Si el usuario manipuló la cámara y pasaron ~4 s sin tocarla, devuelve suavemente el control automático
  if (userCam.active && !userCam.dragging && (now - userCam.lastInput >= userCam.IDLE_MS)) {
    userCam.active = false;
    userCam.recentering = true;
    aLocal(camera.position, state.camPos);
    aLocal(controls.target, state.camLook);
  }

  if (userCam.active) {
    // Acompaña el desplazamiento del foco (ej. la nave en pleno vuelo) para poder orbitarla cómodamente
    if (userCam.hasPrevAnchor) {
      _vAnchorDelta.copy(userCam.anchor).sub(userCam.prevAnchor);
      if (_vAnchorDelta.lengthSq() > 1e-8 && _vAnchorDelta.lengthSq() < 64) {
        aMundo(_vAnchorDelta, _vMundo);
        camera.position.add(_vMundo);
        controls.target.add(_vMundo);
      }
    }
    // Endereza suavemente el balanceo mientras el usuario orbita
    state.camBank += (0 - state.camBank) * (1 - Math.exp(-dt * 8));
    camera.up.set(Math.sin(state.camBank), Math.cos(state.camBank), 0).normalize().applyQuaternion(_qRaiz);
    controls.update();
    aLocal(camera.position, state.camPos);
    aLocal(controls.target, state.camLook);
    userCam.prevAnchor.copy(userCam.anchor);
    userCam.hasPrevAnchor = true;
    return;
  }

  // Modo automático (o recentrado suave tras doble clic / pausa de 4 s)
  const hardCut = (!state.camInitialized) || (state.camHardCut && !userCam.recentering);
  if (hardCut) {
    state.camPos.copy(state.camDesiredPos);
    state.camLook.copy(state.camDesiredLook);
    state.camBank = state.camDesiredBank;
    camera.fov = state.camDesiredFov;
    camera.updateProjectionMatrix();
    state.camInitialized = true;
    userCam.recentering = false;
  } else {
    const speed = userCam.recentering ? 6.5 : state.camLerpSpeed;
    const k = 1 - Math.exp(-dt * speed);
    state.camPos.lerp(state.camDesiredPos, k);
    state.camLook.lerp(state.camDesiredLook, k);
    state.camBank += (state.camDesiredBank - state.camBank) * k;
    if (Math.abs(camera.fov - state.camDesiredFov) > 0.02) {
      camera.fov += (state.camDesiredFov - camera.fov) * k;
      camera.updateProjectionMatrix();
    }
    if (userCam.recentering && state.camPos.distanceToSquared(state.camDesiredPos) < 0.04) {
      userCam.recentering = false;
    }
  }

  aMundo(state.camPos, camera.position);
  camera.up.set(Math.sin(state.camBank), Math.cos(state.camBank), 0).normalize().applyQuaternion(_qRaiz);
  camera.lookAt(aMundo(state.camLook, _vMira));
  controls.target.copy(_vMira);

  userCam.prevAnchor.copy(userCam.anchor);
  userCam.hasPrevAnchor = true;
}

let lastDisplayedPhase = -1;
function updateHUD(phaseIndex, phase, u, now) {
  if (phaseIndex !== lastDisplayedPhase) {
    lastDisplayedPhase = phaseIndex;
    ui.phaseIdx.textContent = `${String(phaseIndex + 1).padStart(2, "0")}/${String(PHASES.length).padStart(2, "0")}`;
    ui.phaseName.textContent = phase.name;
  }
  ui.phaseDetail.textContent = state.subDetail || phase.detail;
  ui.barFill.style.width = `${((state.t / TOTAL_DURATION) * 100).toFixed(2)}%`;
  ui.timeNow.textContent = state.t.toFixed(1).padStart(4, "0") + " s";

  if (phase.id === "countdown") {
    const scaled = u * 10;
    const secIdx = Math.min(9, Math.floor(scaled));
    const displayNum = 10 - secIdx;
    const secFrac = scaled - secIdx;

    ui.cdHud.classList.add("visible");
    ui.cdNum.textContent = String(displayNum).padStart(2, "0");
    ui.cdNum.classList.toggle("hot", displayNum <= 3);
    ui.cdArc.style.strokeDashoffset = (CD_CIRCUMFERENCE * secFrac).toFixed(2);
    ui.cdSub.textContent = displayNum <= 3 ? "Ignición inminente" : "Ignición · Aceleración de rotor";
  } else if (phase.id === "liftoff" && u < 0.16) {
    ui.cdHud.classList.add("visible");
    ui.cdNum.textContent = "00";
    ui.cdNum.classList.add("hot");
    ui.cdArc.style.strokeDashoffset = "0";
    ui.cdSub.textContent = "Despegue";
  } else {
    ui.cdHud.classList.remove("visible");
  }

  const showReady = phase.id === "birth" && u >= 0.34;
  ui.readyHud.classList.toggle("visible", showReady);
  ui.readyHud.classList.toggle("cut", state.linkCut);
  ui.readyText.textContent = state.linkCut ? "Director hijo · enlace cortado" : "Director hijo · listo";

  // Indicador discreto del estado de cámara (libre / retorno tras 4 s / auto)
  if (userCam.active) {
    ui.camBadge.classList.add("cam-free");
    if (userCam.dragging) {
      ui.camBadge.textContent = "CÁMARA: LIBRE";
    } else {
      const rem = Math.max(0, (userCam.IDLE_MS - (now - userCam.lastInput)) / 1000);
      ui.camBadge.textContent = `CÁMARA: LIBRE · ${rem.toFixed(1)} s`;
    }
  } else {
    ui.camBadge.classList.remove("cam-free");
    ui.camBadge.textContent = "CÁMARA: AUTO";
  }

  let fade = 0;
  if (state.t > TOTAL_DURATION - 0.35) fade = (state.t - (TOTAL_DURATION - 0.35)) / 0.35;
  else if (state.t < 0.25) fade = 1 - state.t / 0.25;
  ui.curtain.style.opacity = clamp01(fade).toFixed(3);
}

/* ============================================================================
   9. BUCLE PRINCIPAL (60 fps)
   ============================================================================ */
let prevNow = performance.now();
let acabado = false, nacido = false;

/** Devuelve la cámara y los controles como estaban y libera la escena. `completo`: avisar para viajar al sistema nuevo. */
function terminar(completo) {
  if (acabado) return;
  acabado = true;
  controls.removeEventListener("start", alEmpezar);
  controls.removeEventListener("end", alSoltar);
  canvas.removeEventListener("wheel", alRueda);
  canvas.removeEventListener("dblclick", alDoble);
  hudCaja.remove();
  contenedor.classList.remove("lanzando");
  // Solo lo propio de la raíz: la escena es la de Lince.
  scene.removeFromParent();
  scene.traverse(o => { o.geometry?.dispose(); for (const m of [o.material].flat()) { m?.map?.dispose(); m?.dispose(); } });
  glowTex.dispose();
  Object.assign(controls, prestado.c);
  camera.fov = prestado.fov; camera.near = prestado.near; camera.far = prestado.far; camera.up.copy(prestado.up);
  camera.updateProjectionMatrix(); // la cámara se queda donde está: Lince vuela desde ahí al sistema nuevo
  alTerminar(completo);
}

function tick(now) {
  const dt = Math.min(0.05, (now - prevNow) * 0.001);
  prevNow = now;
  state.elapsed += dt;
  state.t += dt;

  if (state.t >= TOTAL_DURATION) { terminar(true); return; }

  mainDirector.update(state.elapsed);
  if (!nacido && getPhaseAt(state.t).phase.id === "birth") { nacido = true; alNacer?.(); }

  const { index, phase, u } = getPhaseAt(state.t);
  state.phaseIndex = index;

  switch (phase.id) {
    case "director":  updatePhaseDirector(u); break;
    case "assembly":  updatePhaseAssembly(u); break;
    case "countdown": updatePhaseCountdown(u, dt); break;
    case "liftoff":   updatePhaseLiftoff(u, dt); break;
    case "cruise":    updatePhaseCruise(u, dt); break;
    case "arrival":   updatePhaseArrival(u, dt); break;
    case "birth":     updatePhaseBirth(u, dt); break;
  }

  updateCamera(dt, now, phase.id);
  pools.updateParticles(dt);
  pools.updateFlashes(dt, camera);
  updateHUD(index, phase, u, now);
}

resetSequence(0);
return {raiz: scene, escala: S, cuadro: tick, terminar, fase: () => PHASES[state.phaseIndex].id};
}
