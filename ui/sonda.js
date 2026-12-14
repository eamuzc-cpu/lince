/* La sonda (v27): una mini-nave de geometría simplificada con el aire de la Nave B, para las órdenes del director a cada agente
   y para el enlace entre un sistema hijo y el principal. Las geometrías son compartidas (una sola vez); lo suyo por sonda es el
   material (color y desvanecimiento). Son piezas sueltas: NO llevan grupos `part_*` (esos son de la Nave B y los cuenta el E2E). */

/** Largo ≈ 12 unidades, apuntando a +Z. La raíz es una malla (cuerpo) para que `material.opacity` funcione como en las esferas. */
export function crearSondas(THREE) {
  const compartir = g => { g.dispose = () => {}; return g; }; // quien suelta la sonda no libera lo que usan las demás
  const cuerpo = compartir(new THREE.CylinderGeometry(.9, 1.1, 6, 8).rotateX(Math.PI / 2));
  const nariz = compartir(new THREE.ConeGeometry(.9, 3, 8).rotateX(Math.PI / 2).translate(0, 0, 4.5));
  const aleta = compartir(new THREE.BoxGeometry(4.4, .25, 1.8).translate(0, 0, -2.4));
  const motor = compartir(new THREE.SphereGeometry(1, 8, 6).scale(.9, .9, 1.8).translate(0, 0, -3.6));
  // Voyager: la parábola es un torno (perfil curvo), abierta hacia +Z.
  const perfil = Array.from({length: 9}, (_, i) => { const r = i / 8 * 3.6; return new THREE.Vector2(r, r * r * .09); });
  const vPlato = compartir(new THREE.LatheGeometry(perfil, 20).rotateX(Math.PI / 2).translate(0, 0, .9));
  const vCuerpo = compartir(new THREE.CylinderGeometry(1.5, 1.5, 1.4, 6).rotateX(Math.PI / 2));
  const vMastil = compartir(new THREE.CylinderGeometry(.08, .08, 2.2, 4).rotateX(Math.PI / 2).translate(0, 0, 1.8));
  const vBrazo = compartir(new THREE.CylinderGeometry(.07, .07, 6, 4));
  const vRtg = compartir(new THREE.CylinderGeometry(.45, .45, 1.2, 8));
  const vBaliza = compartir(new THREE.SphereGeometry(.45, 8, 6));
  let hub = null; // piezas del Hubble: se crean con el primero y las comparten todos
  return {
    nueva(color) {
      const raiz = new THREE.Mesh(cuerpo, new THREE.MeshStandardMaterial({color: 0xcfd6d9, metalness: .3, roughness: .5, transparent: true}));
      const luz = c => new THREE.MeshBasicMaterial({color: c, transparent: true, blending: THREE.AdditiveBlending, depthWrite: false});
      const n = new THREE.Mesh(nariz, new THREE.MeshBasicMaterial({color})), m = new THREE.Mesh(motor, luz(color));
      const a1 = new THREE.Mesh(aleta, raiz.material), a2 = new THREE.Mesh(aleta, raiz.material);
      a2.rotation.z = Math.PI / 2;
      raiz.add(n, m, a1, a2);
      raiz.userData.sonda = true;
      return raiz;
    },
    /** Sonda tipo Voyager (paquete de información de un sistema hijo al director): cuerpo hexagonal, antena parabólica
        que apunta a +Z (hacia el director), brazo del magnetómetro, brazo de los RTG y una baliza de `color`. ≈ 14 de ancho. */
    voyager(color) {
      const metal = new THREE.MeshStandardMaterial({color: 0xd9dcd6, metalness: .45, roughness: .45, transparent: true, side: THREE.DoubleSide});
      const oro = new THREE.MeshStandardMaterial({color: 0xc9a24a, metalness: .6, roughness: .4, transparent: true});
      const raiz = new THREE.Mesh(vCuerpo, oro);
      const plato = new THREE.Mesh(vPlato, metal), mastil = new THREE.Mesh(vMastil, metal);
      const mag = new THREE.Mesh(vBrazo, metal), rtgBrazo = new THREE.Mesh(vBrazo, metal);
      mag.rotation.z = Math.PI / 2; mag.position.x = 7; mag.scale.y = 1.4;
      rtgBrazo.rotation.z = Math.PI / 2; rtgBrazo.position.x = -4;
      const rtg = [0, 1, 2].map(i => { const r = new THREE.Mesh(vRtg, metal); r.rotation.z = Math.PI / 2; r.position.x = -5 - i * 1.6; return r; });
      const baliza = new THREE.Mesh(vBaliza, new THREE.MeshBasicMaterial({color, transparent: true, blending: THREE.AdditiveBlending, depthWrite: false}));
      baliza.position.set(0, 0, -1.6);
      raiz.add(plato, mastil, mag, rtgBrazo, ...rtg, baliza);
      raiz.userData.sonda = true; raiz.userData.baliza = baliza;
      return raiz;
    },
    /** Telescopio espacial Hubble (abre el Estudio de video): tubo a lo largo de Z con la boca y su tapa abierta en +Z,
        cuerpo de equipos atrás, dos paneles solares y dos antenas. ≈ 25 de largo: cabe en una esfera de radio 16 (`HUBBLE.cuerpo` en hijos.js). */
    hubble() {
      hub ??= piezasHubble();
      const raiz = new THREE.Group(); raiz.scale.setScalar(1.38);
      for (const [geo, mat, lineas] of hub) raiz.add(lineas ? new THREE.LineSegments(geo, mat) : new THREE.Mesh(geo, mat));
      return raiz;
    },
  };
  function piezasHubble() {
    const mat = (color, metalness, roughness, emissive = 0) => compartir(new THREE.MeshStandardMaterial({color, metalness, roughness, emissive, side: THREE.DoubleSide}));
    const plata = mat(0xe6eaec, .1, .45, 0x4c5357), gris = mat(0xa6b0b4, .1, .55, 0x30373a), celda = mat(0x3558a8, .1, .4, 0x14285c), oro = mat(0xe0ad48, .15, .45, 0x4a3208);
    const negro = compartir(new THREE.MeshBasicMaterial({color: 0x05070a})), trazo = compartir(new THREE.LineBasicMaterial({color: 0x8fb0e8, transparent: true, opacity: .55}));
    const tubo = (r1, r2, largo, z, abierto = false) => compartir(new THREE.CylinderGeometry(r1, r2, largo, 24, 1, abierto).rotateX(Math.PI / 2).translate(0, 0, z));
    const aro = (r, z) => compartir(new THREE.TorusGeometry(r, .12, 6, 28).translate(0, 0, z));
    const piezas = [
      [tubo(2.1, 2.1, 9.4, 3.2, true), plata], [tubo(2, 2, .1, 6.6), negro], // el tubo y, hundido en la boca, su fondo oscuro
      [tubo(3, 3, 4.6, -3.7), plata], [tubo(2.1, 3, .7, -1.1), gris], [tubo(2.5, 2.2, 1.5, -6.7), gris], // cuerpo de equipos y popa
      [aro(2.14, 7.9), gris], [aro(2.14, 4.6), gris], [aro(2.14, 1.6), gris], [aro(3.04, -2), oro], [aro(3.04, -5.4), oro],
      [compartir(new THREE.CylinderGeometry(2.1, 2.1, .14, 24).translate(0, 0, 2.1).rotateX(-1.05).translate(0, 2.1, 7.9)), plata], // la tapa, abierta
    ];
    const rejilla = [];
    for (const lado of [-1, 1]) {
      piezas.push([compartir(new THREE.CylinderGeometry(.13, .13, 2.6, 6).rotateZ(Math.PI / 2).translate(lado * 3.2, 0, 1)), gris]);
      piezas.push([compartir(new THREE.BoxGeometry(3.3, .12, 8.6).translate(lado * 6, 0, 1)), celda], [compartir(new THREE.BoxGeometry(.22, .26, 8.9).translate(lado * 4.3, 0, 1)), oro]);
      for (const y of [-.08, .08]) {
        for (let i = 0; i <= 8; i++) { const z = -3.3 + i * 8.6 / 8; rejilla.push(lado * 4.35, y, z, lado * 7.65, y, z); }
        for (let i = 0; i <= 3; i++) { const x = lado * (4.35 + i * 1.1); rejilla.push(x, y, -3.3, x, y, 5.3); }
      }
      // antena de alta ganancia: brazo y plato, arriba y abajo
      piezas.push([compartir(new THREE.CylinderGeometry(.09, .09, 2.8, 5).translate(0, lado * 3.4, .6)), gris]);
      piezas.push([compartir(new THREE.CylinderGeometry(1.05, .35, .4, 16).rotateX(lado < 0 ? Math.PI : 0).translate(0, lado * 4.9, .6)), plata]);
    }
    const g = compartir(new THREE.BufferGeometry()); g.setAttribute('position', new THREE.Float32BufferAttribute(rejilla, 3));
    piezas.push([g, trazo, true]);
    return piezas;
  }
}
