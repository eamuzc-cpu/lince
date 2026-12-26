/* Pieles de planeta para los orbes (v32). Cada agente puede verse como un mundo propio según su oficio:
   Lógica es una ciudad-planeta con anillo-estación y naves, Explorador un observatorio, Mecánico un planeta de robots…
   Un id sin piel propia recibe un planeta genérico de su color, así un equipo distinto nunca se queda sin dibujo.
   Se activa en Configuración › Apariencia › «Aspecto de los orbes». Este módulo no importa nada: recibe THREE y lo demás. */

/**
 * @param THREE
 * @param deps {camera, CSS2DObject, glow}
 * @returns {piel(a, opc) → {grupo, anima(t, dt, act, sol)}, propia(id) → bool}
 */
export function crearPieles(THREE, {camera, CSS2DObject, glow}) {
const C = c => new THREE.Color(c);
const canvasTex = (w, h, dibujar) => { const c = document.createElement('canvas'); c.width = w; c.height = h; dibujar(c.getContext('2d'), w, h);
  const t = new THREE.CanvasTexture(c); t.colorSpace = THREE.SRGBColorSpace; t.anisotropy = 4; return t; };
const halo = (color, escala, op) => { const sp = new THREE.Sprite(new THREE.SpriteMaterial({map:glow, color, transparent:true, opacity:op, blending:THREE.AdditiveBlending, depthWrite:false})); sp.scale.setScalar(escala); return sp; };
const aditivo = (color, op = 1, extra = {}) => new THREE.MeshBasicMaterial({color, transparent:true, opacity:op, blending:THREE.AdditiveBlending, depthWrite:false, side:THREE.DoubleSide, ...extra});
const v1 = new THREE.Vector3(), v2 = new THREE.Vector3();

/* =================== shaders de superficie (la luz viene del sol de SU sistema: uSol) =================== */
const NOISE = `
vec3 mod289(vec3 x){return x-floor(x*(1./289.))*289.;}
vec4 mod289(vec4 x){return x-floor(x*(1./289.))*289.;}
vec4 permute(vec4 x){return mod289(((x*34.)+1.)*x);}
vec4 taylorInvSqrt(vec4 r){return 1.79284291400159-.85373472095314*r;}
float snoise(vec3 v){
  const vec2 C=vec2(1./6.,1./3.); const vec4 D=vec4(0.,.5,1.,2.);
  vec3 i=floor(v+dot(v,C.yyy)); vec3 x0=v-i+dot(i,C.xxx);
  vec3 g=step(x0.yzx,x0.xyz); vec3 l=1.-g; vec3 i1=min(g.xyz,l.zxy); vec3 i2=max(g.xyz,l.zxy);
  vec3 x1=x0-i1+C.xxx; vec3 x2=x0-i2+C.yyy; vec3 x3=x0-D.yyy;
  i=mod289(i);
  vec4 p=permute(permute(permute(i.z+vec4(0.,i1.z,i2.z,1.))+i.y+vec4(0.,i1.y,i2.y,1.))+i.x+vec4(0.,i1.x,i2.x,1.));
  float n_=.142857142857; vec3 ns=n_*D.wyz-D.xzx;
  vec4 j=p-49.*floor(p*ns.z*ns.z); vec4 x_=floor(j*ns.z); vec4 y_=floor(j-7.*x_);
  vec4 x=x_*ns.x+ns.yyyy; vec4 y=y_*ns.x+ns.yyyy; vec4 h=1.-abs(x)-abs(y);
  vec4 b0=vec4(x.xy,y.xy); vec4 b1=vec4(x.zw,y.zw);
  vec4 s0=floor(b0)*2.+1.; vec4 s1=floor(b1)*2.+1.; vec4 sh=-step(h,vec4(0.));
  vec4 a0=b0.xzyw+s0.xzyw*sh.xxyy; vec4 a1=b1.xzyw+s1.xzyw*sh.zzww;
  vec3 p0=vec3(a0.xy,h.x); vec3 p1=vec3(a0.zw,h.y); vec3 p2=vec3(a1.xy,h.z); vec3 p3=vec3(a1.zw,h.w);
  vec4 norm=taylorInvSqrt(vec4(dot(p0,p0),dot(p1,p1),dot(p2,p2),dot(p3,p3)));
  p0*=norm.x; p1*=norm.y; p2*=norm.z; p3*=norm.w;
  vec4 m=max(.6-vec4(dot(x0,x0),dot(x1,x1),dot(x2,x2),dot(x3,x3)),0.); m=m*m;
  return 42.*dot(m*m,vec4(dot(p0,x0),dot(p1,x1),dot(p2,x2),dot(p3,x3)));
}
float fbm(vec3 p){float a=.5,s=0.;for(int i=0;i<5;i++){s+=a*snoise(p);p*=2.03;a*=.5;}return s;}`;

const VERT = `varying vec3 vP; varying vec3 vN; varying vec3 vW;
void main(){ vP=normalize(position); vec4 w=modelMatrix*vec4(position,1.); vW=w.xyz; vN=normalize(mat3(modelMatrix)*normal); gl_Position=projectionMatrix*viewMatrix*w; }`;

const FRAG = `uniform float uTime,uMode,uScale,uSeed,uCity,uAct;
uniform vec3 uC1,uC2,uC3,uC4,uCityC,uRim,uSol;
varying vec3 vP; varying vec3 vN; varying vec3 vW;
${NOISE}
void main(){
  vec3 N=normalize(vN); vec3 L=normalize(uSol-vW); vec3 V=normalize(cameraPosition-vW);
  float d=dot(N,L); float dif=max(d,0.); float night=smoothstep(.12,-.25,d);
  vec3 p=vP*uScale+uSeed; vec3 col; vec3 em=vec3(0.);
  if(uMode<.5){ // rocoso / océano
    float h=fbm(p); float lat=abs(vP.y);
    col = h<0. ? mix(uC1*.55,uC1,smoothstep(-.6,0.,h)) : mix(uC2,uC3,smoothstep(0.,.5,h));
    col = mix(col,uC4,smoothstep(.78,.92,lat+h*.25));
    float c=smoothstep(.45,.7,snoise(p*7.))*step(.02,h);
    em+=uCityC*c*uCity*night*1.8;
  } else if(uMode<1.5){ // gaseoso
    float w=fbm(p*.55+vec3(0.,0.,uTime*.02));
    float b=sin(vP.y*uScale*4.2+w*3.2);
    col=mix(uC1,uC2,b*.5+.5); col=mix(col,uC3,smoothstep(.25,.85,fbm(p*1.4+w+uTime*.01)));
    col=mix(col,uC4,smoothstep(.55,.9,sin(vP.y*uScale*11.+w*5.)*.5+.5)*.35);
  } else if(uMode<2.5){ // lava
    float r=pow(1.-abs(snoise(p)),7.); float r2=pow(1.-abs(snoise(p*2.4+7.)),9.);
    float k=max(r,r2*.8);
    col=mix(uC1,uC2,fbm(p*2.)*.5+.5)*(1.-k*.6);
    em+=uC3*k*(1.1+.7*sin(uTime*2.+p.x*3.))*(1.+uAct*1.2) + uC4*pow(k,3.)*.8;
  } else if(uMode<3.5){ // tecnológico
    float lon=atan(vP.z,vP.x); float lat=asin(clamp(vP.y,-1.,1.));
    vec2 g=vec2(lon*uScale*4.,lat*uScale*4.);
    vec2 f=abs(fract(g)-.5); float line=smoothstep(.46,.5,max(f.x,f.y));
    vec2 g2=g*4.; vec2 f2=abs(fract(g2)-.5); float fine=smoothstep(.47,.5,max(f2.x,f2.y));
    float panel=snoise(vec3(floor(g),uSeed))*.5+.5;
    col=mix(uC1,uC2,panel*.7); col=mix(col,uC3,line*.55+fine*.12);
    float h=fbm(p);
    float zona=smoothstep(-.15,.25,h);
    float ventanas=step(.72,snoise(vec3(floor(g2),5.)))*zona;
    float blink=.55+.45*sin(uTime*(2.+uAct*4.)+panel*30.);
    em+=uCityC*(line*zona*1.3+ventanas)*(night*1.5+.12)*blink*uCity;
    em+=uC4*line*(.12+uAct*.3);
    float pulso=smoothstep(.97,1.,sin(lon*3.+uTime*(1.5+uAct*3.)))*line; em+=uC4*pulso*2.;
  } else if(uMode<4.5){ // cristal
    vec3 q=floor(p*2.2); float cell=snoise(q*.7)*.5+.5;
    vec3 Nf=normalize(N+ (vec3(snoise(q),snoise(q+3.),snoise(q+7.)))*.35);
    float spark=pow(max(dot(reflect(-L,Nf),V),0.),24.);
    col=mix(uC1,uC2,cell);
    em+=uC3*(spark*2.6+smoothstep(.78,1.,cell)*.35*(1.+uAct*1.5));
    dif=max(dot(Nf,L),0.);
  } else { // placas / hielo / metal
    float h=fbm(p); col=mix(uC1,uC2,h*.5+.5);
    float cr=pow(1.-abs(snoise(p*1.7)),11.); col=mix(col,uC3,cr*.8);
    em+=uCityC*cr*uCity*(night*1.2+.2)*(1.+uAct);
  }
  float spec=pow(max(dot(reflect(-L,N),V),0.),22.)*.22;
  vec3 lit=col*(.08+dif*1.1)+spec*dif;
  float fr=pow(1.-max(dot(N,V),0.),3.2);
  lit+=uRim*fr*(.18+dif*.9);
  gl_FragColor=vec4(lit+em,1.);
  #include <colorspace_fragment>
}`;
const MODOS = {roca:0, gas:1, lava:2, tec:3, cristal:4, placas:5};
let U = null; // uniformes compartidos (tiempo y sol) de la piel que se está construyendo
function matPlaneta(o, u = U) {
  return new THREE.ShaderMaterial({vertexShader:VERT, fragmentShader:FRAG, uniforms:{
    uTime:u.uTime, uSol:u.uSol, uMode:{value:MODOS[o.modo]}, uScale:{value:o.escala ?? 2.2}, uSeed:{value:o.semilla ?? Math.random()*50}, uCity:{value:o.ciudad ?? 0}, uAct:{value:0},
    uC1:{value:C(o.c[0])}, uC2:{value:C(o.c[1])}, uC3:{value:C(o.c[2])}, uC4:{value:C(o.c[3])}, uCityC:{value:C(o.luces ?? '#ffffff')}, uRim:{value:C(o.borde ?? o.c[2])}}});
}
const ATM_V = `varying vec3 vN; varying vec3 vW; void main(){ vec4 w=modelMatrix*vec4(position,1.); vW=w.xyz; vN=normalize(mat3(modelMatrix)*normal); gl_Position=projectionMatrix*viewMatrix*w; }`;
const ATM_F = `uniform vec3 uC,uSol; uniform float uK; varying vec3 vN; varying vec3 vW;
void main(){ vec3 V=normalize(cameraPosition-vW); float i=pow(clamp(1.05-abs(dot(normalize(vN),V)),0.,1.),3.5);
 float luz=.35+.65*max(dot(normalize(vN),normalize(uSol-vW)),0.); gl_FragColor=vec4(uC*i*uK*luz,1.);
 #include <colorspace_fragment>
}`;
function atmosfera(R, color, k = 1.4, esc = 1.16, u = U) {
  return new THREE.Mesh(new THREE.SphereGeometry(R*esc, 48, 32), new THREE.ShaderMaterial({vertexShader:ATM_V, fragmentShader:ATM_F,
    uniforms:{uC:{value:C(color)}, uK:{value:k}, uSol:u.uSol}, side:THREE.BackSide, transparent:true, blending:THREE.AdditiveBlending, depthWrite:false}));
}
const NUB_F = `uniform float uTime; uniform vec3 uSol; varying vec3 vP; varying vec3 vN; varying vec3 vW; ${NOISE}
void main(){ vec3 N=normalize(vN); float dif=max(dot(N,normalize(uSol-vW)),0.);
 float n=fbm(vP*3.2+vec3(uTime*.015,0.,uTime*.01)); float a=smoothstep(.05,.55,n)*.85;
 gl_FragColor=vec4(vec3(1.)*(.08+dif*1.05),a);
 #include <colorspace_fragment>
}`;
function nubes(R, u = U) { const m = new THREE.ShaderMaterial({vertexShader:VERT, fragmentShader:NUB_F, uniforms:{uTime:u.uTime, uSol:u.uSol}, transparent:true, depthWrite:false});
  return new THREE.Mesh(new THREE.SphereGeometry(R*1.025, 64, 48), m); }

/* Anillo con UV a lo largo del ángulo (u) y del radio (v), para texturas de canvas. */
function anilloGeo(r1, r2, seg = 256, rep = 1) {
  const g = new THREE.RingGeometry(r1, r2, seg, 1), uv = g.attributes.uv;
  for (let j = 0; j <= 1; j++) for (let i = 0; i <= seg; i++) uv.setXY(j*(seg + 1) + i, i/seg*rep, j);
  return g;
}
/* superficie estándar: esfera con shader + atmósfera; devuelve la malla que gira */
function superficie(nd, o, R = nd.R, padre = nd.eje) {
  const m = matPlaneta(o); nd.mats.push(m);
  const mesh = new THREE.Mesh(o.geo ?? new THREE.SphereGeometry(R, 96, 64), m); padre.add(mesh);
  if (o.atm !== false) padre.add(atmosfera(R, o.atm ?? o.c[2], o.atmK ?? 1.4));
  return mesh;
}
function nave(color, esc = 1) {
  const g = new THREE.Group();
  const cuerpo = new THREE.Mesh(new THREE.ConeGeometry(.55*esc, 2.6*esc, 6).rotateX(Math.PI/2), new THREE.MeshStandardMaterial({color:0xd8dde6, metalness:.7, roughness:.3}));
  const alas = new THREE.Mesh(new THREE.BoxGeometry(2.2*esc, .12*esc, .8*esc), new THREE.MeshStandardMaterial({color:0x9aa6b8, metalness:.6, roughness:.4}));
  alas.position.z = -.6*esc;
  const motor = halo(color, 3.2*esc, .95); motor.position.z = -1.5*esc;
  const estela = new THREE.Mesh(new THREE.ConeGeometry(.35*esc, 3.4*esc, 8, 1, true).rotateX(-Math.PI/2), aditivo(color, .45)); estela.position.z = -3*esc;
  g.add(cuerpo, alas, motor, estela); return g;
}
const orientar = (obj, padre, pos, sig) => { obj.position.copy(pos); padre.localToWorld(v1.copy(sig)); obj.lookAt(v1); };

/* =================== ayudas compartidas por los planetas =================== */
const UP = new THREE.Vector3(0, 1, 0), ZZ_ = new THREE.Vector3(0, 0, 1);
/* n puntos repartidos parejo sobre una esfera unitaria (espiral de Fibonacci) */
const fib = n => Array.from({length:n}, (_, i) => { const y = 1 - (i + .5)/n*2, r = Math.sqrt(1 - y*y), th = i*2.399963; return new THREE.Vector3(Math.cos(th)*r, y, Math.sin(th)*r); });
/* deja un objeto parado sobre la superficie: su +Y mira hacia afuera */
const plantar = (obj, dir, R) => { obj.position.copy(dir).multiplyScalar(R); obj.quaternion.setFromUnitVectors(UP, dir); return obj; };
/* paleta de 4 tonos (oscuro, base, claro, medio) desde un color */
const paleta = hex => { const c = C(hex), h = {}; c.getHSL(h);
  return [new THREE.Color().setHSL(h.h, h.s*.8, h.l*.35), c.clone(), new THREE.Color().setHSL(h.h, h.s*.6, Math.min(.92, h.l*1.6)), new THREE.Color().setHSL(h.h, h.s, h.l*.7)].map(x => '#' + x.getHexString()); };
const metalM = (color, extra = {}) => new THREE.MeshStandardMaterial({color, metalness:.75, roughness:.32, ...extra});
const brilloM = (color, k = 1) => new THREE.MeshStandardMaterial({color, emissive:color, emissiveIntensity:k, roughness:.4});
/* satélite chico: cuerpo dorado, dos paneles, antena y luz */
function satelite(esc = 1, luz = '#7fffe0') {
  const g = new THREE.Group();
  g.add(new THREE.Mesh(new THREE.BoxGeometry(.9*esc, .9*esc, 1.3*esc), metalM(0xd9b45a, {roughness:.25})));
  for (const s of [-1, 1]) { const p = new THREE.Mesh(new THREE.BoxGeometry(2.4*esc, .05*esc, .85*esc), new THREE.MeshStandardMaterial({color:0x173f6e, metalness:.4, roughness:.3, emissive:0x0b3a66, emissiveIntensity:.6}));
    p.position.x = s*1.75*esc; g.add(p); }
  const ant = new THREE.Mesh(new THREE.CylinderGeometry(.04*esc, .04*esc, 1.2*esc), metalM(0xffffff)); ant.position.y = .9*esc; g.add(ant);
  const foco = halo(luz, 2.2*esc, .9); foco.position.y = 1.5*esc; g.add(foco); g.userData.foco = foco;
  return g;
}
/* texto o figura en un canvas cuadrado, para sprites */
const iconoTex = (dibujar, n = 128) => canvasTex(n, n, (g) => dibujar(g, n));
/* une piezas [[geometría, color], …] en UNA geometría con color por vértice: un tipo de robot = una sola llamada de dibujo */
function unir(piezas) {
  const pos = [], nor = [], col = [], c = new THREE.Color();
  for (const [g0, color] of piezas) { const g = g0.index ? g0.toNonIndexed() : g0; c.set(color);
    pos.push(...g.attributes.position.array); nor.push(...g.attributes.normal.array);
    for (let i = 0; i < g.attributes.position.count; i++) col.push(c.r, c.g, c.b); }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3)); g.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
  return g;
}

const CONSTRUIR = {
  /* ---------- LÓGICA: ciudad-planeta, anillo-estación, naves ---------- */
  logica(nd) {
    const R = nd.R;
    const surf = superficie(nd, {modo:'tec', c:['#07112a', '#13305c', '#2E7DF6', '#6fd3ff'], escala:2.6, ciudad:1, luces:'#a8e4ff', atm:'#3d8bff', atmK:1.7});
    // anillo-estación: cuerpo con paneles y ventanas + capa de balizas aditiva
    const texAnillo = canvasTex(2048, 128, (g, w, h) => {
      g.fillStyle = '#0a1222'; g.fillRect(0, 0, w, h);
      for (let x = 0; x < w; x += 16 + Math.random()*40) { const ancho = 10 + Math.random()*36; g.fillStyle = `hsl(215,35%,${12 + Math.random()*14}%)`; g.fillRect(x, 18, ancho, h - 36); }
      g.fillStyle = '#2E7DF6'; g.fillRect(0, 12, w, 4); g.fillRect(0, h - 16, w, 4);
      g.fillStyle = '#6fd3ff'; for (let j = 0; j < 900; j++) { if (Math.random() < .55) g.fillRect(Math.random()*w, 26 + Math.random()*(h - 52), 3, 2); }
      g.fillStyle = 'rgba(111,211,255,.25)'; for (let x = 0; x < w; x += 128) g.fillRect(x, 0, 6, h);
    });
    const texBalizas = canvasTex(2048, 128, (g, w, h) => { for (let x = 0; x < w; x += 64) { g.fillStyle = x % 256 ? '#6fd3ff' : '#ff5a4a'; g.beginPath(); g.arc(x + 8, 14, 5, 0, 6.28); g.fill(); g.beginPath(); g.arc(x + 40, h - 14, 4, 0, 6.28); g.fill(); } });
    texAnillo.wrapS = texBalizas.wrapS = THREE.RepeatWrapping;
    const anillo = new THREE.Group(); anillo.rotation.x = -Math.PI/2 + .28; nd.eje.add(anillo);
    const cuerpo = new THREE.Mesh(anilloGeo(R*1.7, R*2.15, 256, 2), new THREE.MeshStandardMaterial({map:texAnillo, side:THREE.DoubleSide, metalness:.5, roughness:.5, emissive:0xffffff, emissiveMap:texAnillo, emissiveIntensity:.45}));
    const balizas = new THREE.Mesh(anilloGeo(R*1.7, R*2.15, 256, 2), new THREE.MeshBasicMaterial({map:texBalizas, transparent:true, blending:THREE.AdditiveBlending, depthWrite:false, side:THREE.DoubleSide}));
    balizas.position.z = .05;
    const fino = new THREE.Mesh(new THREE.RingGeometry(R*2.32, R*2.36, 256), aditivo('#6fd3ff', .5));
    anillo.add(cuerpo, balizas, fino);
    // estación espacial acoplada al anillo
    const est = new THREE.Group();
    est.add(new THREE.Mesh(new THREE.TorusGeometry(2.4, .45, 10, 32), new THREE.MeshStandardMaterial({color:0xcfd8e6, metalness:.7, roughness:.3})));
    est.add(new THREE.Mesh(new THREE.CylinderGeometry(.5, .5, 6, 10).rotateX(Math.PI/2), new THREE.MeshStandardMaterial({color:0xaab4c4, metalness:.7, roughness:.35})));
    for (const s of [-1, 1]) { const panel = new THREE.Mesh(new THREE.BoxGeometry(5, .08, 1.8), new THREE.MeshStandardMaterial({color:0x1d3f8a, metalness:.4, roughness:.3, emissive:0x0a2a6a, emissiveIntensity:.6})); panel.position.set(s*4.4, 0, 0); est.add(panel); }
    est.add(Object.assign(halo('#6fd3ff', 4, .8), {}));
    est.position.set(R*1.92, 0, 0); anillo.add(est);
    // naves: unas en órbita, otras subiendo y bajando entre anillo y superficie
    const naves = [];
    for (let j = 0; j < 10; j++) { const s = nave(j % 3 ? '#6fd3ff' : '#ffb347', .55 + Math.random()*.25); nd.sitio.add(s);
      naves.push({s, fase:Math.random()*6.28, vel:.5 + Math.random()*.6, incl:(Math.random() - .5)*1.6, rot:Math.random()*6.28, sube:j >= 5, rr:R*(1.35 + Math.random()*1.3)}); }
    const cam = (n, t) => { const rad = n.sube ? R*1.15 + (R*1.05)*(.5 + .5*Math.sin(t*.6 + n.fase)) : n.rr;
      const q = t*n.vel + n.fase; v2.set(Math.cos(q)*rad, Math.sin(q*2)*R*.08, Math.sin(q)*rad).applyAxisAngle(new THREE.Vector3(1,0,0), n.incl).applyAxisAngle(new THREE.Vector3(0,1,0), n.rot); return v2.clone(); };
    let tt = 0;
    return (t, dt, act) => {
      surf.rotation.y += dt*.05; anillo.rotation.z += dt*(.04 + act*.12);
      texBalizas.offset.x = (t*.02) % 1; balizas.material.opacity = .55 + .45*Math.sin(t*4);
      tt += dt*(1 + act*1.8);
      naves.forEach((n, j) => { const visible = j < 6 || act > .3; n.s.visible = visible; if (!visible) return; orientar(n.s, nd.sitio, cam(n, tt), cam(n, tt + .03)); });
      est.rotation.z += dt*.3;
    };
  },

  /* ---------- EXPLORADOR: observatorio, telescopios y enjambre de satélites ---------- */
  explorador(nd) {
    const R = nd.R;
    const surf = superficie(nd, {modo:'roca', c:['#0b5f6b', '#3d7f6a', '#b9ab84', '#f2f7f7'], escala:1.6, ciudad:.7, luces:'#9ffff0', atm:'#5fe3ff', atmK:1.8});
    const nub = nubes(R); nd.eje.add(nub);
    // radiotelescopios en la superficie (giran con el planeta y cabecean)
    const platos = fib(22).filter(d => Math.abs(d.y) < .8).map(d => {
      const g = new THREE.Group(), cabeza = new THREE.Group();
      g.add(new THREE.Mesh(new THREE.CylinderGeometry(.18, .32, 1.1, 8).translate(0, .55, 0), metalM(0xcfd6dc)));
      const plato = new THREE.Mesh(new THREE.SphereGeometry(1.15, 20, 8, 0, 6.283, 0, 1.0), new THREE.MeshStandardMaterial({color:0xf1f4f6, metalness:.5, roughness:.35, side:THREE.DoubleSide}));
      plato.rotation.x = Math.PI; plato.position.y = 1.15; cabeza.add(plato);
      const foco = new THREE.Mesh(new THREE.CylinderGeometry(.07, .07, 1.0), metalM(0xffffff)); foco.position.y = .55; cabeza.add(foco);
      const punta = halo('#9ffff0', 1.4, .9); punta.position.y = 1.05; cabeza.add(punta);
      cabeza.position.y = 1.1; g.add(cabeza); plantar(g, d, R*.995); surf.add(g); return {cabeza, fase:Math.random()*6.28};
    });
    // JWST: 18 espejos hexagonales dorados + parasol en capas + puntales
    const jwst = new THREE.Group();
    const hexM = new THREE.MeshStandardMaterial({color:0xffc84a, metalness:1, roughness:.12, emissive:0x7a4a00, emissiveIntensity:.35});
    for (let q = -2; q <= 2; q++) for (let r = -2; r <= 2; r++) { const s = -q - r; if (Math.max(Math.abs(q), Math.abs(r), Math.abs(s)) > 2 || (q === 0 && r === 0)) continue;
      const h = new THREE.Mesh(new THREE.CylinderGeometry(.62, .62, .12, 6).rotateX(Math.PI/2), hexM); h.position.set((q + r/2)*1.12, r*.97, 0); h.rotation.z = Math.PI/6; jwst.add(h); }
    for (let k = 0; k < 4; k++) { const capa = new THREE.Mesh(new THREE.PlaneGeometry(7.5 - k*.5, 4.6 - k*.3), new THREE.MeshStandardMaterial({color:k % 2 ? 0xb9a6e8 : 0xe8e2ff, metalness:.8, roughness:.25, side:THREE.DoubleSide}));
      capa.rotation.x = -Math.PI/2; capa.rotation.z = Math.PI/4; capa.position.set(0, -3.3 - k*.22, 1.5); jwst.add(capa); }
    for (const a of [0, 2.094, 4.188]) { const p = new THREE.Mesh(new THREE.CylinderGeometry(.05, .05, 4.2), metalM(0xdddddd)); p.position.set(Math.cos(a)*1.4, Math.sin(a)*1.4, 2); p.lookAt(0, 0, 4.2); p.rotateX(Math.PI/2); jwst.add(p); }
    const secundario = halo('#ffe9a8', 1.6, .9); secundario.position.z = 4; jwst.add(secundario);
    jwst.scale.setScalar(.85); nd.sitio.add(jwst);
    // dos telescopios de tubo
    const tubos = [0, 1].map(j => { const g = new THREE.Group();
      g.add(new THREE.Mesh(new THREE.CylinderGeometry(1, 1, 5.5, 24, 1, true).rotateX(Math.PI/2), new THREE.MeshStandardMaterial({color:0xeef2f5, metalness:.55, roughness:.3, side:THREE.DoubleSide})));
      const fondo = new THREE.Mesh(new THREE.CircleGeometry(.98, 24), new THREE.MeshBasicMaterial({color:0x050808})); fondo.position.z = -2.6; g.add(fondo);
      const lente = halo('#7fffe0', 2.4, .55); lente.position.z = 2.8; g.add(lente);
      for (const s of [-1, 1]) { const p = new THREE.Mesh(new THREE.BoxGeometry(3.6, .06, 1.6), new THREE.MeshStandardMaterial({color:0x173f6e, emissive:0x0b3a66, emissiveIntensity:.6})); p.position.set(s*2.8, 0, -1); g.add(p); }
      const haz = new THREE.Mesh(new THREE.ConeGeometry(2.4, 26, 24, 1, true).rotateX(-Math.PI/2).translate(0, 0, 15.5), new THREE.ShaderMaterial({transparent:true, depthWrite:false, blending:THREE.AdditiveBlending, side:THREE.DoubleSide,
        uniforms:{uK:{value:0}}, vertexShader:`varying vec2 vU; void main(){vU=uv; gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}`,
        fragmentShader:`uniform float uK; varying vec2 vU; void main(){ gl_FragColor=vec4(.45,1.,.88,(vU.y)*.22*uK); }`}));
      g.add(haz); g.scale.setScalar(.7); nd.sitio.add(g); return {g, haz, fase:j*Math.PI}; });
    // enjambre de satélites en 3 capas, unidos por una red de luz
    const capas = [{n:10, r:R*1.5, incl:.2, vel:.5}, {n:9, r:R*1.85, incl:-.9, vel:-.35}, {n:9, r:R*2.25, incl:1.2, vel:.25}];
    const sats = []; capas.forEach((c, ci) => { for (let j = 0; j < c.n; j++) { const s = satelite(.42 + ci*.06); nd.sitio.add(s); sats.push({s, c, ci, fase:j/c.n*6.283}); } });
    const enlaces = new THREE.LineSegments(new THREE.BufferGeometry().setAttribute('position', new THREE.BufferAttribute(new Float32Array(sats.length*6), 3)),
      new THREE.LineBasicMaterial({color:'#4CC9B0', transparent:true, opacity:.35, blending:THREE.AdditiveBlending, depthWrite:false}));
    nd.sitio.add(enlaces);
    const ejeX = new THREE.Vector3(1, 0, 0), ejeZ = new THREE.Vector3(0, 0, 1);
    let tt = 0;
    return (t, dt, act) => {
      surf.rotation.y += dt*.05; nub.rotation.y += dt*.065; tt += dt*(1 + act*1.6);
      platos.forEach(p => { p.cabeza.rotation.x = Math.sin(t*.4 + p.fase)*.5; p.cabeza.rotation.z = Math.cos(t*.3 + p.fase)*.4; });
      jwst.position.set(Math.cos(tt*.12)*R*2.9, R*.9, Math.sin(tt*.12)*R*2.9); jwst.lookAt(v1.set(0, 40000, 0)); jwst.rotateX(-Math.PI/2); // mira al espacio profundo, parasol hacia el planeta
      tubos.forEach((o, j) => { const q = tt*.18 + o.fase; o.g.position.set(Math.cos(q)*R*2.6, Math.sin(q*.5)*R*1.1*(j ? -1 : 1), Math.sin(q)*R*2.6);
        nd.sitio.localToWorld(v1.copy(o.g.position).multiplyScalar(3)); o.g.lookAt(v1); o.haz.material.uniforms.uK.value = act; });
      const arr = enlaces.geometry.attributes.position.array;
      sats.forEach((o, j) => { const q = tt*o.c.vel*.35 + o.fase; o.s.position.set(Math.cos(q)*o.c.r, 0, Math.sin(q)*o.c.r).applyAxisAngle(ejeX, o.c.incl).applyAxisAngle(ejeZ, o.ci*.7);
        o.s.lookAt(nd.sitio.localToWorld(v1.set(0, 0, 0))); o.s.userData.foco.material.opacity = (Math.sin(t*3 + j) > .3) ? 1 : .2; });
      sats.forEach((o, j) => { const sig = sats[(j + 1) % sats.length], b = sig.ci === o.ci ? sig : sats[(j + 3) % sats.length];
        arr.set([o.s.position.x, o.s.position.y, o.s.position.z, b.s.position.x, b.s.position.y, b.s.position.z], j*6); });
      enlaces.geometry.attributes.position.needsUpdate = true; enlaces.material.opacity = .22 + act*.35 + .08*Math.sin(t*2);
    };
  },

  /* ---------- IMPLEMENTADOR: planeta en construcción ---------- */
  implementador(nd) {
    const R = nd.R;
    const nucleo = superficie(nd, {modo:'lava', c:['#2a1a10', '#4a3020', '#ffb35a', '#fff3c0'], escala:2, atm:'#8FB8DE', atmK:1.3}, R*.86);
    const dirs = fib(300), N = dirs.length, hexR = R*.122, alto = R*.14;
    const losas = new THREE.InstancedMesh(new THREE.CylinderGeometry(hexR, hexR*.92, alto, 6), new THREE.MeshStandardMaterial({color:0xffffff, metalness:.7, roughness:.35}), N);
    const bordes = new THREE.InstancedMesh(new THREE.CylinderGeometry(hexR*1.01, hexR*1.01, alto*.12, 6), brilloM(0x8FB8DE, 1.1), N);
    nd.eje.add(losas, bordes);
    const col = new THREE.Color(), puesta = new Array(N).fill(true), reservada = new Array(N).fill(false), m4 = new THREE.Matrix4(), q4 = new THREE.Quaternion(), cero = new THREE.Vector3(0, 0, 0), uno = new THREE.Vector3(1, 1, 1);
    for (let j = 0; j < N; j++) losas.setColorAt(j, col.setHSL(.6, .12 + Math.random()*.1, .16 + Math.random()*.1));
    const fijar = (j, escala = 1) => { q4.setFromUnitVectors(UP, dirs[j]);
      m4.compose(v1.copy(dirs[j]).multiplyScalar(R*.93 + alto/2), q4, escala ? uno : cero); losas.setMatrixAt(j, m4);
      m4.compose(v1.copy(dirs[j]).multiplyScalar(R*.93 + alto*1.01), q4, escala ? uno : cero); bordes.setMatrixAt(j, m4);
      losas.instanceMatrix.needsUpdate = bordes.instanceMatrix.needsUpdate = true; };
    const quitarZona = () => { const c = dirs[Math.floor(Math.random()*N)]; dirs.forEach((d, j) => { if (d.dot(c) > .86 && puesta[j]) { puesta[j] = false; fijar(j, 0); } }); };
    for (let j = 0; j < N; j++) fijar(j);
    quitarZona(); quitarZona(); quitarZona();
    // anillo de acopio con losas apiladas
    const acopio = new THREE.Group(); acopio.rotation.x = .25; nd.eje.add(acopio);
    acopio.add(new THREE.Mesh(new THREE.TorusGeometry(R*2.35, .3, 8, 120).rotateX(Math.PI/2), metalM(0x9fb4c8)));
    const pilas = new THREE.InstancedMesh(new THREE.CylinderGeometry(hexR, hexR, alto*.5, 6), metalM(0xcfd9e4), 48);
    for (let j = 0; j < 48; j++) { const q = j/48*6.283; m4.compose(v1.set(Math.cos(q)*R*2.35, .6 + (j % 3)*.8, Math.sin(q)*R*2.35), q4.identity(), uno); pilas.setMatrixAt(j, m4); }
    acopio.add(pilas);
    // drones de obra
    const dron = () => { const g = new THREE.Group();
      g.add(new THREE.Mesh(new THREE.BoxGeometry(1.2, .45, 1.2), metalM(0xe6edf5)));
      for (let k = 0; k < 4; k++) { const q = k*1.5708 + .785; const brazo = new THREE.Mesh(new THREE.BoxGeometry(1.6, .12, .12), metalM(0x8a96a8)); brazo.position.set(Math.cos(q)*.7, .1, Math.sin(q)*.7); brazo.rotation.y = -q; g.add(brazo);
        const helice = new THREE.Mesh(new THREE.CircleGeometry(.5, 16).rotateX(-Math.PI/2), aditivo('#cfe6ff', .35)); helice.position.set(Math.cos(q)*1.35, .25, Math.sin(q)*1.35); g.add(helice); }
      const luz = halo('#ffb35a', 1.6, .9); luz.position.y = -.4; g.add(luz);
      const carga = new THREE.Mesh(new THREE.CylinderGeometry(hexR, hexR*.92, alto, 6), metalM(0xb8c8da)); carga.position.y = -1.1; g.add(carga);
      nd.eje.add(g); return {g, carga, fase:'libre', t:0, desde:new THREE.Vector3(), hasta:new THREE.Vector3(), j:-1}; };
    const drones = Array.from({length:8}, dron);
    const destellos = [];
    const bez = (a, b, u, alto2) => v2.copy(a).lerp(b, u).setLength(v1.copy(a).lerp(b, u).length() + Math.sin(u*Math.PI)*alto2);
    let proxQuitar = 6;
    return (t, dt, act) => {
      nucleo.rotation.y += dt*.1; acopio.rotation.y += dt*.05;
      const activos = act > .3 ? 8 : 4;
      drones.forEach((d, k) => {
        d.g.visible = k < activos || d.fase !== 'libre';
        if (d.fase === 'libre') { if (k >= activos) return; const libres = []; puesta.forEach((p, j) => { if (!p && !reservada[j]) libres.push(j); });
          if (!libres.length) return; d.j = libres[Math.floor(Math.random()*libres.length)]; reservada[d.j] = true;
          const q = Math.random()*6.283; acopio.updateMatrix(); d.desde.set(Math.cos(q)*R*2.35, 1.5, Math.sin(q)*R*2.35).applyMatrix4(acopio.matrix);
          d.hasta.copy(dirs[d.j]).multiplyScalar(R*.93 + alto/2 + 1.1); d.fase = 'lleva'; d.t = 0; d.carga.visible = true; }
        const vel = act > .3 ? 1.1 : .6;
        if (d.fase === 'lleva') { d.t += dt*vel*.55; const u = Math.min(1, d.t); d.g.position.copy(bez(d.desde, d.hasta, u, R*.6));
          d.g.quaternion.setFromUnitVectors(UP, v1.copy(d.g.position).normalize());
          if (u >= 1) { puesta[d.j] = true; reservada[d.j] = false; fijar(d.j); d.carga.visible = false;
            const f = halo('#ffd9a0', 6, 1); f.position.copy(dirs[d.j]).multiplyScalar(R*1.08); nd.eje.add(f); destellos.push({f, v:1});
            d.fase = 'vuelve'; d.t = 0; d.hasta2 = d.desde.clone(); d.desde2 = d.g.position.clone(); } }
        else if (d.fase === 'vuelve') { d.t += dt*vel*.7; const u = Math.min(1, d.t); d.g.position.copy(bez(d.desde2, d.hasta2, u, R*.4)); if (u >= 1) d.fase = 'libre'; }
        d.g.children.forEach(c => { if (c.geometry?.type === 'CircleGeometry') c.rotation.y += dt*30; });
      });
      for (let j = destellos.length - 1; j >= 0; j--) { const o = destellos[j]; o.v -= dt*1.5; o.f.material.opacity = Math.max(0, o.v); o.f.scale.setScalar(6 + (1 - o.v)*6); if (o.v <= 0) { nd.eje.remove(o.f); destellos.splice(j, 1); } }
      if (t > proxQuitar) { proxQuitar = t + (act > .3 ? 5 : 9); if (puesta.filter(p => !p).length < 40) quitarZona(); }
    };
  },

  /* ---------- FRONTEND: todo el planeta es una pantalla viva ---------- */
  frontend(nd) {
    const R = nd.R, W = 2048, H = 1024;
    const lienzo = document.createElement('canvas'); lienzo.width = W/2; lienzo.height = H/2; const g = lienzo.getContext('2d'); g.scale(.5, .5); // (v32) mitad de resolución: el planeta nunca ocupa 2048 px
    const tex = new THREE.CanvasTexture(lienzo); tex.colorSpace = THREE.SRGBColorSpace; tex.anisotropy = 8;
    const pantalla = new THREE.Mesh(new THREE.SphereGeometry(R, 96, 64), new THREE.MeshBasicMaterial({map:tex}));
    nd.eje.add(pantalla, atmosfera(R, '#a6ff3c', 1.9, 1.14));
    const verde = '#b6ff5c', tenue = 'rgba(182,255,92,';
    const tipos = ['tarjeta', 'grafico', 'boton', 'lista', 'campo', 'avatar', 'interruptor', 'progreso', 'tabla'];
    let comps = [], proxComp = 0;
    const rr = (x, y, w, h, r) => { g.beginPath(); g.roundRect(x, y, w, h, r); };
    function nuevoComp(t) { const tipo = tipos[Math.floor(Math.random()*tipos.length)];
      const w = {boton:150, avatar:110, interruptor:120, campo:300, progreso:320}[tipo] ?? 220 + Math.random()*120, h = {boton:56, avatar:110, interruptor:60, campo:60, progreso:40}[tipo] ?? 150 + Math.random()*90;
      for (let intento = 0; intento < 12; intento++) { const x = Math.random()*(W - w), y = 200 + Math.random()*(H - 400 - h);
        if (!comps.some(c => x < c.x + c.w + 20 && c.x < x + w + 20 && y < c.y + c.h + 20 && c.y < y + h + 20)) { comps.push({tipo, x, y, w, h, nace:t, datos:Array.from({length:8}, () => Math.random())}); return; } } }
    function dibujar(t, act) {
      g.fillStyle = '#04100a'; g.fillRect(0, 0, W, H);
      g.strokeStyle = tenue + '.07)'; g.lineWidth = 1; for (let x = 0; x < W; x += 32) { g.beginPath(); g.moveTo(x, 0); g.lineTo(x, H); g.stroke(); } for (let y = 0; y < H; y += 32) { g.beginPath(); g.moveTo(0, y); g.lineTo(W, y); g.stroke(); }
      // barras de navegación en los polos visibles
      g.fillStyle = tenue + '.18)'; g.fillRect(0, 150, W, 34); g.fillRect(0, H - 184, W, 34);
      for (let x = 30; x < W; x += 180) { g.fillStyle = tenue + '.55)'; g.fillRect(x, 162, 90, 10); }
      comps = comps.filter(c => t - c.nace < 9);
      comps.forEach(c => {
        const edad = t - c.nace, entra = Math.min(1, edad/.45), sale = Math.max(0, Math.min(1, (9 - edad)/.6)), e = 1 - Math.pow(1 - entra, 3), a = e*sale;
        g.save(); g.globalAlpha = a; g.translate(c.x + c.w/2, c.y + c.h/2); g.scale(.6 + .4*e, .6 + .4*e); g.translate(-c.w/2, -c.h/2);
        g.fillStyle = 'rgba(14,40,10,.92)'; g.strokeStyle = verde; g.lineWidth = 3; rr(0, 0, c.w, c.h, 14); g.fill(); g.stroke();
        const p = Math.min(1, edad/1.6);
        g.fillStyle = verde;
        if (c.tipo === 'tarjeta') { g.fillRect(18, 18, c.w*.55*p, 16); for (let k = 0; k < 4; k++) { g.fillStyle = tenue + '.5)'; g.fillRect(18, 52 + k*24, (c.w - 36)*c.datos[k]*p, 10); } g.fillStyle = verde; rr(c.w - 96, c.h - 44, 78, 28, 14); g.fill(); }
        else if (c.tipo === 'grafico') { for (let k = 0; k < 7; k++) { const hh = (c.h - 50)*c.datos[k]*p; g.fillRect(18 + k*((c.w - 36)/7), c.h - 18 - hh, (c.w - 36)/7 - 8, hh); } }
        else if (c.tipo === 'boton') { g.globalAlpha = a*(.65 + .35*Math.sin(t*5)); rr(6, 6, c.w - 12, c.h - 12, 22); g.fill(); g.fillStyle = '#04100a'; g.fillRect(c.w*.3, c.h/2 - 5, c.w*.4, 10); }
        else if (c.tipo === 'lista') { for (let k = 0; k < 5; k++) { g.beginPath(); g.arc(30, 30 + k*((c.h - 40)/5), 8, 0, 6.28); g.fill(); g.fillStyle = tenue + '.5)'; g.fillRect(48, 25 + k*((c.h - 40)/5), (c.w - 70)*c.datos[k]*p, 10); g.fillStyle = verde; } }
        else if (c.tipo === 'campo') { const n = Math.floor((edad*8) % 24); g.fillStyle = tenue + '.6)'; g.fillRect(16, c.h/2 - 6, Math.min(n, 18)*12, 12); if (Math.sin(t*8) > 0) { g.fillStyle = verde; g.fillRect(18 + Math.min(n, 18)*12, c.h/2 - 14, 4, 28); } }
        else if (c.tipo === 'avatar') { g.beginPath(); g.arc(c.w/2, c.h*.4, 22, 0, 6.28); g.fill(); g.beginPath(); g.arc(c.w/2, c.h + 8, 40, Math.PI, 0); g.fill(); }
        else if (c.tipo === 'interruptor') { const on = Math.sin(t*1.5 + c.datos[0]*6) > 0; g.fillStyle = on ? verde : tenue + '.25)'; rr(14, 14, c.w - 28, c.h - 28, 16); g.fill(); g.fillStyle = '#e8ffd0'; g.beginPath(); g.arc(on ? c.w - 32 : 32, c.h/2, 13, 0, 6.28); g.fill(); }
        else if (c.tipo === 'progreso') { g.fillStyle = tenue + '.2)'; rr(10, 12, c.w - 20, c.h - 24, 8); g.fill(); g.fillStyle = verde; rr(10, 12, (c.w - 20)*((edad*.25) % 1), c.h - 24, 8); g.fill(); }
        else { for (let fy = 0; fy < 5; fy++) for (let fx = 0; fx < 4; fx++) { g.fillStyle = fy ? tenue + (.25 + .3*c.datos[(fx + fy) % 8]) + ')' : verde; g.fillRect(14 + fx*((c.w - 28)/4), 14 + fy*((c.h - 28)/5), (c.w - 28)/4 - 6, (c.h - 28)/5 - 6); } }
        g.restore();
      });
      // línea de escaneo
      const sy = (t*180) % H; const gr = g.createLinearGradient(0, sy - 60, 0, sy); gr.addColorStop(0, tenue + '0)'); gr.addColorStop(1, tenue + (.18 + act*.2) + ')'); g.fillStyle = gr; g.fillRect(0, sy - 60, W, 60);
      tex.needsUpdate = true;
    }
    // componentes que se despegan de la pantalla y salen al espacio
    const fichas = ['boton', 'tarjeta', 'grafico', 'interruptor'].map(tipo => canvasTex(256, 160, (c) => {
      c.fillStyle = 'rgba(14,40,10,.85)'; c.strokeStyle = verde; c.lineWidth = 5; c.beginPath(); c.roundRect(4, 4, 248, 152, 18); c.fill(); c.stroke(); c.fillStyle = verde;
      if (tipo === 'boton') { c.beginPath(); c.roundRect(40, 50, 176, 60, 30); c.fill(); }
      else if (tipo === 'tarjeta') { c.fillRect(24, 24, 120, 16); c.fillStyle = tenue + '.55)'; for (let k = 0; k < 3; k++) c.fillRect(24, 60 + k*26, 140 + k*20, 10); }
      else if (tipo === 'grafico') { for (let k = 0; k < 6; k++) { const hh = 20 + Math.random()*100; c.fillRect(24 + k*36, 136 - hh, 24, hh); } }
      else { c.beginPath(); c.roundRect(60, 50, 136, 60, 30); c.fill(); c.fillStyle = '#e8ffd0'; c.beginPath(); c.arc(166, 80, 22, 0, 6.28); c.fill(); } }));
    const vuelan = []; let proxVuelo = 0;
    return (t, dt, act) => {
      pantalla.rotation.y += dt*.05;
      if (t > proxComp) { proxComp = t + (act > .3 ? .18 : .55); nuevoComp(t); }
      if (Math.floor(t*10) !== Math.floor((t - dt)*10)) dibujar(t, act); // 10 cuadros por segundo bastan para la pantalla
      if (t > proxVuelo && vuelan.length < 12) { proxVuelo = t + (act > .3 ? .45 : 1.4);
        nd.sitio.worldToLocal(v1.copy(camera.position)).normalize(); v1.add(v2.set(Math.random() - .5, Math.random() - .5, Math.random() - .5).multiplyScalar(1.4)).normalize();
        const m = new THREE.Mesh(new THREE.PlaneGeometry(R*.55, R*.34), new THREE.MeshBasicMaterial({map:fichas[Math.floor(Math.random()*4)], transparent:true, blending:THREE.AdditiveBlending, depthWrite:false, side:THREE.DoubleSide}));
        nd.sitio.add(m); vuelan.push({m, dir:v1.clone(), nace:t, giro:(Math.random() - .5)*.6}); }
      for (let j = vuelan.length - 1; j >= 0; j--) { const o = vuelan[j], edad = t - o.nace, salida = Math.min(1, edad/1.6), e = 1 - Math.pow(1 - salida, 3);
        o.dir.applyAxisAngle(UP, dt*o.giro*salida);
        o.m.position.copy(o.dir).multiplyScalar(R*(1.02 + e*1.6)); o.m.lookAt(camera.position); o.m.scale.setScalar(.3 + e*.7);
        o.m.material.opacity = edad < 6 ? 1 : Math.max(0, 1 - (edad - 6)/1.5);
        if (edad > 7.5) { nd.sitio.remove(o.m); o.m.material.dispose(); o.m.geometry.dispose(); vuelan.splice(j, 1); } }
    };
  },

  /* ---------- SCRIPTS: fábrica de copias con doble hélice ---------- */
  scripts(nd) {
    const R = nd.R;
    const surf = superficie(nd, {modo:'tec', c:['#2a0718', '#5c1438', '#f0569b', '#ffc1dc'], escala:3.4, ciudad:1, luces:'#ff9ccc', atm:'#ff7ab8', atmK:1.6});
    // doble hélice de bloques idénticos {} que envuelve al planeta
    const tex = canvasTex(128, 128, (c) => { c.fillStyle = '#3a0a22'; c.fillRect(0, 0, 128, 128); c.strokeStyle = '#ffc1dc'; c.lineWidth = 6; c.strokeRect(5, 5, 118, 118);
      c.fillStyle = '#ffe4f0'; c.font = '700 64px "JetBrains Mono", monospace'; c.textAlign = 'center'; c.textBaseline = 'middle'; c.fillText('{}', 64, 68); });
    const N = 160, cubos = new THREE.InstancedMesh(new THREE.BoxGeometry(.85, .85, .85), new THREE.MeshStandardMaterial({map:tex, emissive:0xf0569b, emissiveMap:tex, emissiveIntensity:.8, roughness:.4}), N*2);
    const helice = new THREE.Group(); helice.rotation.x = .35; helice.add(cubos); nd.eje.add(helice);
    const peldanos = new THREE.LineSegments(new THREE.BufferGeometry().setAttribute('position', new THREE.BufferAttribute(new Float32Array(N*6), 3)),
      new THREE.LineBasicMaterial({color:'#ff9ccc', transparent:true, opacity:.55, blending:THREE.AdditiveBlending, depthWrite:false})); helice.add(peldanos);
    const Rt = R*1.9, rh = R*.3, vueltas = 7, m4 = new THREE.Matrix4(), q4 = new THREE.Quaternion(), e = new THREE.Euler(), uno = new THREE.Vector3(1, 1, 1);
    const punto = (u, fase, out) => { const a = u*6.283, b = a*vueltas + fase; return out.set((Rt + rh*Math.cos(b))*Math.cos(a), rh*Math.sin(b), (Rt + rh*Math.cos(b))*Math.sin(a)); };
    // impresora: un arco que barre el planeta con su cabezal
    const impresora = new THREE.Group(); nd.eje.add(impresora);
    impresora.add(new THREE.Mesh(new THREE.TorusGeometry(R*1.28, .35, 8, 64, Math.PI).rotateZ(-Math.PI/2), metalM(0xffd6ea, {emissive:0x5c1438, emissiveIntensity:.5})));
    const cabezal = new THREE.Group(); cabezal.add(new THREE.Mesh(new THREE.BoxGeometry(1.6, 1.6, 1.6), metalM(0xffffff)));
    const boquilla = halo('#ffd0ea', 5, 1); boquilla.position.x = -1.2; cabezal.add(boquilla);
    const rayo = new THREE.Mesh(new THREE.CylinderGeometry(.08, .5, R*.25, 12, 1, true).rotateZ(Math.PI/2), aditivo('#ff9ccc', .6)); rayo.position.x = -R*.14; cabezal.add(rayo);
    impresora.add(cabezal);
    let off = 0;
    return (t, dt, act) => {
      surf.rotation.y += dt*.06; off += dt*(.012 + act*.05);
      const arr = peldanos.geometry.attributes.position.array;
      for (let j = 0; j < N; j++) { const u = (j/N + off) % 1;
        punto(u, 0, v1); e.set(t*.8 + j, t*.6, 0); q4.setFromEuler(e); m4.compose(v1, q4, uno); cubos.setMatrixAt(j, m4);
        punto(u, Math.PI, v2); m4.compose(v2, q4, uno); cubos.setMatrixAt(j + N, m4);
        arr.set([v1.x, v1.y, v1.z, v2.x, v2.y, v2.z], j*6); }
      cubos.instanceMatrix.needsUpdate = true; peldanos.geometry.attributes.position.needsUpdate = true;
      impresora.rotation.y += dt*(.35 + act*1.4);
      const b = Math.sin(t*(1.2 + act*2))*1.35; cabezal.position.set(Math.cos(b)*R*1.28, Math.sin(b)*R*1.28, 0); cabezal.rotation.z = b;
      boquilla.material.opacity = .6 + .4*Math.sin(t*20);
    };
  },

  /* ---------- DOCUMENTADOR: archivo con anillo de texto y páginas ---------- */
  documentador(nd) {
    const R = nd.R;
    const surf = superficie(nd, {modo:'placas', c:['#2a1d5c', '#6b56c9', '#d8ccff', '#fff'], escala:2.2, ciudad:.8, luces:'#c9b8ff', atm:'#9c86ff', atmK:1.5});
    const glifos = 'λ Σ { } ## — fn → ≡ ∴ § ¶ ⟨⟩ README · v2 · índice · capítulo · nota · ref · ';
    const tex = canvasTex(4096, 96, (g, w, h) => { g.fillStyle = 'rgba(123,97,255,.12)'; g.fillRect(0, 0, w, h); g.font = '600 30px "JetBrains Mono", monospace';
      for (let fila = 0; fila < 2; fila++) { let x = 0; g.fillStyle = fila ? 'rgba(216,204,255,.95)' : 'rgba(170,150,255,.8)'; while (x < w) { const s = glifos.split(' ')[Math.floor(Math.random()*24)] + ' '; g.fillText(s, x, 36 + fila*40); x += g.measureText(s).width + 8; } } });
    tex.wrapS = THREE.RepeatWrapping;
    const anillo = new THREE.Mesh(anilloGeo(R*1.6, R*2.05, 256, 1), new THREE.MeshBasicMaterial({map:tex, transparent:true, side:THREE.DoubleSide, depthWrite:false, blending:THREE.AdditiveBlending}));
    anillo.rotation.x = -Math.PI/2 + .2; nd.eje.add(anillo);
    const paginas = Array.from({length:7}, (_, j) => { const p = new THREE.Mesh(new THREE.PlaneGeometry(2.4, 3.1), new THREE.MeshStandardMaterial({color:0xece6ff, emissive:0x7b61ff, emissiveIntensity:.25, side:THREE.DoubleSide, roughness:.8}));
      nd.sitio.add(p); return {p, fase:j/7*6.283, alto:(Math.random() - .5)*R*1.6, rr:R*(1.7 + Math.random()*.9)}; });
    return (t, dt, act) => { surf.rotation.y += dt*.04; tex.offset.x -= dt*(.004 + act*.02);
      paginas.forEach(o => { const q = t*(.12 + act*.4) + o.fase; o.p.position.set(Math.cos(q)*o.rr, o.alto + Math.sin(t + o.fase)*2, Math.sin(q)*o.rr); o.p.rotation.set(t*.5 + o.fase, t*.7, Math.sin(t*(1 + act*4) + o.fase)*.5); }); };
  },

  /* ---------- SEGUNDO CEREBRO: gemelos que se cambian con el cerebro del Director ---------- */
  'segundo-cerebro'(nd) {
    const R = nd.R, par = new THREE.Group(); nd.eje.add(par);
    const ranuras = [new THREE.Group(), new THREE.Group()]; par.add(...ranuras);
    const N = 40, pp = new Float32Array(N*3), gp = new THREE.BufferGeometry(); gp.setAttribute('position', new THREE.BufferAttribute(pp, 3));
    const puente = new THREE.Line(gp, new THREE.LineBasicMaterial({color:'#f0d8ff', transparent:true, blending:THREE.AdditiveBlending, depthWrite:false})); par.add(puente);
    const brillo = halo('#e8c8ff', R*2, .5); par.add(brillo);
    // un «cerebro» es un planetita con su nombre; se puede mover entre el sistema binario y el Director
    nd.crearCerebro = (cer, radio) => { const g = new THREE.Group(); const pal = paleta(cer.color);
      const m = matPlaneta({modo:'gas', c:pal, escala:2, atm:cer.color}, nd.u); nd.mats.push(m);
      const s = new THREE.Mesh(new THREE.SphereGeometry(radio, 64, 48), m); g.add(s, atmosfera(radio, cer.color, 1.6, 1.16, nd.u));
      const et = document.createElement('div'); et.style.cssText = `pointer-events:none;font:600 9px/1.2 "JetBrains Mono",monospace;color:${cer.color};opacity:.85;white-space:nowrap;text-shadow:0 0 4px #000`;
      const nm = document.createElement('span'); nm.className = 'nm'; nm.textContent = cer.nombre; et.append(nm);
      const lab = new CSS2DObject(et); lab.position.y = radio + 3; lab.center.set(.5, 1); g.add(lab);
      g.userData = {cer, s, lab}; return g; };
    nd.ranuras = ranuras; nd.radios = [R, R*.8];
    nd.cerebros.slice(0, 2).forEach((cer, j) => ranuras[j].add(nd.crearCerebro(cer, nd.radios[j])));
    /* Cambio de cerebro del Director: un gemelo (por turnos) vuela al sol y el cerebro que dirigía sale del sol a su lugar.
       `entra`/`sale`: {nombre, color}. Si el gemelo que vuela no es el que entra, se rebautiza antes de salir. */
    const vuelos = []; let turno = 0;
    const raiz = () => { let r = nd.sitio; while (r.parent) r = r.parent; return r; };
    nd.cambiar = (entra, sale) => {
      const j = ranuras.findIndex(r => r.children[0]?.userData.cer?.nombre === entra.nombre), k = j >= 0 ? j : turno++ % 2;
      const r = ranuras[k], va = r.children[0], esc = r.getWorldScale(v1).x;
      if (va) { if (va.userData.cer.nombre !== entra.nombre) { va.userData.cer = entra; va.userData.lab.element.querySelector('.nm').textContent = entra.nombre; }
        raiz().attach(va); vuelos.push({obj:va, t:0, desde:va.position.clone(), esc:va.scale.x, aSol:true}); }
      if (sale) { const nuevo = nd.crearCerebro(sale, nd.radios[k]); nuevo.scale.setScalar(esc*.05); raiz().add(nuevo); nuevo.position.copy(nd.u.uSol.value);
        vuelos.push({obj:nuevo, t:0, desde:nd.u.uSol.value.clone(), esc, r, aSol:false}); }
    };
    const soltarCerebro = g => { g.traverse(o => { if (o.isCSS2DObject) o.element.remove(); o.geometry?.dispose(); o.material?.dispose(); }); g.removeFromParent(); };
    return (t, dt, act) => {
      for (let i = vuelos.length - 1; i >= 0; i--) { const o = vuelos[i]; o.t = Math.min(1, o.t + dt*.45); const e = o.t < .5 ? 2*o.t*o.t : 1 - Math.pow(-2*o.t + 2, 2)/2;
        if (o.aSol) { o.obj.position.copy(o.desde).lerp(nd.u.uSol.value, e); o.obj.scale.setScalar(o.esc*(1 - e*.95)); }
        else { o.r.getWorldPosition(v2); o.obj.position.copy(o.desde).lerp(v2, e); o.obj.scale.setScalar(o.esc*(.05 + e*.95)); }
        o.obj.position.y += Math.sin(e*Math.PI)*R*4*(o.esc || 1);
        if (o.t >= 1) { vuelos.splice(i, 1); if (o.aSol) soltarCerebro(o.obj); else { o.r.attach(o.obj); o.obj.position.set(0, 0, 0); o.obj.quaternion.identity(); o.obj.scale.setScalar(1); } } }
      par.rotation.y += dt*.5; ranuras[0].position.x = -R*1.35; ranuras[1].position.x = R*1.42;
      ranuras.forEach((r, j) => r.children.forEach(c => c.userData.s && (c.userData.s.rotation.y += dt*(j ? -.25 : .2))));
      const desde = -R*.35, hasta = R*.62;
      for (let j = 0; j < N; j++) { const u = j/(N - 1), ruido = (act > .3 ? 1.6 : .5)*Math.sin(u*Math.PI)*(Math.random() - .5); pp.set([desde + (hasta - desde)*u, ruido, ruido*.6], j*3); }
      gp.attributes.position.needsUpdate = true; puente.material.opacity = act > .3 ? .6 + .4*Math.random() : .55; brillo.material.opacity = .25 + .25*Math.sin(t*3);
    };
  },

  /* ---------- HERMES: gigante dorado alado, caduceo y mensajeros ---------- */
  hermes(nd) {
    const R = nd.R;
    const surf = superficie(nd, {modo:'gas', c:['#6b4a0c', '#e0b84a', '#fff1c1', '#a8741a'], escala:1.6, atm:'#ffd36b', atmK:1.6});
    const pluma = (claro) => canvasTex(2048, 256, (g, w, h) => { for (let x = 0; x < w; x += 12) { const largo = h*(.4 + .55*Math.abs(Math.sin(x*.011 + (claro ? 1 : 0)))); const gr = g.createLinearGradient(0, h, 0, h - largo);
      gr.addColorStop(0, claro ? 'rgba(255,248,220,.98)' : 'rgba(255,224,140,.95)'); gr.addColorStop(1, 'rgba(201,162,39,0)'); g.fillStyle = gr; g.beginPath(); g.ellipse(x, h - largo/2, 5.5, largo/2, .28, 0, 6.28); g.fill();
      g.strokeStyle = 'rgba(120,80,10,.55)'; g.lineWidth = 1.2; g.beginPath(); g.moveTo(x, h); g.lineTo(x + largo*.13, h - largo); g.stroke();
      for (let k = 0; k < 6; k++) { const yy = h - largo*(k/6); g.beginPath(); g.moveTo(x + largo*.13*(k/6), yy); g.lineTo(x + largo*.13*(k/6) + 5, yy - 7); g.stroke(); } } });
    const texA = pluma(false), texB = pluma(true); texA.wrapS = texB.wrapS = THREE.RepeatWrapping;
    const alas = new THREE.Group(); alas.rotation.x = -Math.PI/2 + .25; nd.eje.add(alas);
    const capa1 = new THREE.Mesh(anilloGeo(R*1.35, R*2.55, 256, 3), new THREE.MeshBasicMaterial({map:texA, transparent:true, side:THREE.DoubleSide, depthWrite:false}));
    const capa2 = new THREE.Mesh(anilloGeo(R*1.25, R*1.95, 256, 4), new THREE.MeshBasicMaterial({map:texB, transparent:true, side:THREE.DoubleSide, depthWrite:false})); capa2.position.z = .1;
    alas.add(capa1, capa2);
    // polvo dorado en el anillo
    const NP = 700, pp = new Float32Array(NP*3); for (let j = 0; j < NP; j++) { const q = Math.random()*6.283, r = R*(1.3 + Math.random()*1.35); pp.set([Math.cos(q)*r, Math.sin(q)*r, (Math.random() - .5)*.8], j*3); }
    const polvo = new THREE.Points(new THREE.BufferGeometry().setAttribute('position', new THREE.BufferAttribute(pp, 3)), new THREE.PointsMaterial({color:'#ffe9a8', size:1.6, sizeAttenuation:false, transparent:true, opacity:.8, blending:THREE.AdditiveBlending, depthWrite:false}));
    alas.add(polvo);
    // caduceo: dos serpientes de luz enroscadas en el eje
    const serpientes = [0, Math.PI].map(f => { const pts = []; for (let k = 0; k <= 120; k++) { const u = k/120, a = u*6.283*2.5 + f; pts.push(new THREE.Vector3(Math.cos(a)*R*1.13, (u - .5)*R*2.9, Math.sin(a)*R*1.13)); }
      const m = new THREE.Mesh(new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts), 240, .32, 8), brilloM(0xffd36b, 1.2)); nd.eje.add(m);
      const cabeza = halo('#fff1c1', 4, 1); cabeza.position.copy(pts[120]); m.add(cabeza); return m; });
    const vara = new THREE.Mesh(new THREE.CylinderGeometry(.35, .35, R*3.2, 12), metalM(0xfff1c1, {emissive:0xc9a227, emissiveIntensity:.5})); nd.eje.add(vara);
    // luna mensajera con estela
    const luna = new THREE.Mesh(new THREE.SphereGeometry(R*.16, 32, 24), new THREE.MeshStandardMaterial({color:0xfff1c1, emissive:0xffc84a, emissiveIntensity:.7})); nd.sitio.add(luna); luna.add(halo('#ffd36b', R*.9, .8));
    const N = 110, pc = new Float32Array(N*3), gc = new THREE.BufferGeometry(); gc.setAttribute('position', new THREE.BufferAttribute(pc, 3));
    nd.sitio.add(new THREE.Points(gc, new THREE.PointsMaterial({color:'#ffe08a', size:2.6, sizeAttenuation:false, transparent:true, opacity:.8, blending:THREE.AdditiveBlending, depthWrite:false})));
    // sobres que salen a la web y vuelven
    const sobreTex = canvasTex(128, 88, (g) => { g.fillStyle = '#fff6dc'; g.fillRect(4, 4, 120, 80); g.strokeStyle = '#a8741a'; g.lineWidth = 4; g.strokeRect(4, 4, 120, 80);
      g.beginPath(); g.moveTo(4, 4); g.lineTo(64, 50); g.lineTo(124, 4); g.stroke(); g.fillStyle = '#c9302c'; g.beginPath(); g.arc(64, 50, 9, 0, 6.28); g.fill(); });
    const sobres = Array.from({length:9}, (_, j) => { const m = new THREE.Mesh(new THREE.PlaneGeometry(2.6, 1.8), new THREE.MeshBasicMaterial({map:sobreTex, transparent:true, side:THREE.DoubleSide}));
      m.add(Object.assign(halo('#ffd36b', 4, .6), {})); nd.sitio.add(m);
      return {m, dir:new THREE.Vector3(Math.random() - .5, (Math.random() - .5)*.6, Math.random() - .5).normalize(), fase:j/9}; });
    let q = 0, cola = 0;
    return (t, dt, act) => { surf.rotation.y += dt*.09; texA.offset.x += dt*.01; texB.offset.x -= dt*.014; polvo.rotation.z += dt*.06;
      serpientes.forEach((s, j) => s.rotation.y += dt*(j ? -.3 : .3)*(1 + act*2));
      q += dt*(.9 + act*2.2); luna.position.set(Math.cos(q)*R*3.1, Math.sin(q*1.7)*R*.6, Math.sin(q)*R*3.1);
      for (let k = 0; k < (act > .3 ? 3 : 1); k++) pc.set([luna.position.x + (Math.random() - .5), luna.position.y + (Math.random() - .5), luna.position.z + (Math.random() - .5)], (cola++ % N)*3);
      gc.attributes.position.needsUpdate = true;
      sobres.forEach(s => { const u = ((t*(.12 + act*.25) + s.fase) % 1), ida = Math.sin(u*Math.PI); s.m.visible = u > .03 && u < .97;
        s.m.position.copy(s.dir).multiplyScalar(R*(1.2 + ida*5.5)); s.m.lookAt(camera.position); s.m.rotation.z += Math.sin(t*3 + s.fase*9)*.1; });
    };
  },

  /* ---------- ANALISTA: hielo con anillo-ecualizador de datos ---------- */
  analista(nd) {
    const R = nd.R;
    const surf = superficie(nd, {modo:'placas', c:['#6fa9cf', '#e6f4ff', '#bff0ff', '#fff'], escala:2, ciudad:1, luces:'#7fdcff', atm:'#9fdcff', atmK:1.7});
    const N = 64, barras = new THREE.InstancedMesh(new THREE.BoxGeometry(.9, 1, .9).translate(0, .5, 0), new THREE.MeshStandardMaterial({color:0xffffff, metalness:.2, roughness:.4, emissive:0x5FA8D3, emissiveIntensity:.8}), N);
    const anillo = new THREE.Group(); anillo.rotation.x = .3; anillo.add(barras); nd.eje.add(anillo);
    const base = new THREE.Mesh(new THREE.RingGeometry(R*1.75, R*1.8, 128), aditivo('#7fdcff', .6)); base.rotation.x = -Math.PI/2; anillo.add(base);
    const col = new THREE.Color(); for (let j = 0; j < N; j++) barras.setColorAt(j, col.setHSL(.55 + j/N*.12, .7, .62));
    const m4 = new THREE.Matrix4(), q4 = new THREE.Quaternion();
    return (t, dt, act) => { surf.rotation.y += dt*.04; anillo.rotation.y += dt*.08;
      for (let j = 0; j < N; j++) { const q = j/N*6.283; const alto = act > .3 ? 1 + 6*Math.abs(Math.sin(t*3 + j*.7)*Math.sin(t*1.3 + j*.21)) : 1 + 2.2*(.5 + .5*Math.sin(j*.4 + t*.6));
        m4.compose(v1.set(Math.cos(q)*R*1.78, 0, Math.sin(q)*R*1.78), q4.identity(), v2.set(1, alto, 1)); barras.setMatrixAt(j, m4); }
      barras.instanceMatrix.needsUpdate = true; };
  },

  /* ---------- REVISOR: control de calidad con lupa gigante ---------- */
  revisor(nd) {
    const R = nd.R;
    const surf = superficie(nd, {modo:'tec', c:['#2a1406', '#5a3010', '#ff8205', '#ffd0a0'], escala:2.2, ciudad:.7, luces:'#ffb060', atm:'#ff9a3c', atmK:1.4});
    // lupa: aro metálico, vidrio con brillo de borde, mango y haz
    const lupa = new THREE.Group(); nd.sitio.add(lupa);
    const rL = R*.62;
    lupa.add(new THREE.Mesh(new THREE.TorusGeometry(rL, .55, 16, 96), metalM(0xffb35c, {emissive:0xff8205, emissiveIntensity:.35})));
    lupa.add(new THREE.Mesh(new THREE.TorusGeometry(rL - .7, .12, 8, 96), brilloM(0xffe2b0, 1.5)));
    const vidrio = new THREE.Mesh(new THREE.CircleGeometry(rL, 64), new THREE.ShaderMaterial({transparent:true, depthWrite:false, side:THREE.DoubleSide,
      vertexShader:`varying vec2 vU; void main(){vU=uv; gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}`,
      fragmentShader:`varying vec2 vU; void main(){ vec2 p=vU-.5; float r=length(p)*2.; float borde=pow(r,6.)*.55; float reflejo=smoothstep(.06,0.,abs(p.x+p.y*.6-.18))*smoothstep(.9,.4,r)*.35;
        gl_FragColor=vec4(vec3(1.,.92,.8),.07+borde+reflejo); }`}));
    lupa.add(vidrio);
    const mango = new THREE.Mesh(new THREE.CylinderGeometry(.55, .7, R*.9, 16), metalM(0x5a3010)); mango.position.set(0, -(rL + R*.45), 0); lupa.add(mango);
    const haz = new THREE.Mesh(new THREE.CylinderGeometry(rL*.3, rL*.95, R*.5, 48, 1, true).rotateX(Math.PI/2).translate(0, 0, R*.25), aditivo('#ffd9a0', .12)); lupa.add(haz);
    const mancha = halo('#fff0d0', R*.8, .7); nd.sitio.add(mancha);
    // marcas ✓ y ✗ que quedan en la superficie revisada
    const marcaTex = (ok) => iconoTex((g, n) => { g.lineCap = 'round'; g.lineWidth = n*.14; g.strokeStyle = ok ? '#5dff8a' : '#ff4a3a'; g.shadowColor = g.strokeStyle; g.shadowBlur = 16; g.beginPath();
      if (ok) { g.moveTo(n*.2, n*.55); g.lineTo(n*.42, n*.76); g.lineTo(n*.82, n*.28); } else { g.moveTo(n*.25, n*.25); g.lineTo(n*.75, n*.75); g.moveTo(n*.75, n*.25); g.lineTo(n*.25, n*.75); } g.stroke(); });
    const tOk = marcaTex(true), tNo = marcaTex(false), marcas = [];
    let proxMarca = 0, a = 0;
    return (t, dt, act) => { surf.rotation.y += dt*.03;
      a += dt*(.25 + act*.8); const b = Math.sin(a*.7)*.8;
      nd.sitio.worldToLocal(v2.copy(camera.position)).normalize().add(v1.set(Math.cos(a)*.75, Math.sin(b)*.6, Math.sin(a)*.75)).normalize();
      lupa.position.copy(v2).multiplyScalar(R*1.55); lupa.lookAt(nd.sitio.localToWorld(v1.set(0, 0, 0)));
      mancha.position.copy(v2).multiplyScalar(R*1.02); mancha.material.opacity = .45 + .25*Math.sin(t*6);
      if (t > proxMarca) { proxMarca = t + (act > .3 ? .35 : 1.1);
        const ok = Math.random() > .22, sp = new THREE.Sprite(new THREE.SpriteMaterial({map:ok ? tOk : tNo, transparent:true, depthWrite:false}));
        nd.sitio.localToWorld(v1.copy(v2).multiplyScalar(R*1.04)); surf.worldToLocal(v1); sp.position.copy(v1); surf.add(sp); marcas.push({sp, nace:t}); }
      for (let j = marcas.length - 1; j >= 0; j--) { const m = marcas[j], edad = t - m.nace; m.sp.scale.setScalar(R*.17*Math.min(1, edad*4)*(edad < .25 ? 1.3 : 1));
        m.sp.material.opacity = edad < 6 ? 1 : Math.max(0, 1 - (edad - 6)); if (edad > 7) { surf.remove(m.sp); m.sp.material.dispose(); marcas.splice(j, 1); } }
    };
  },

  /* ---------- VISIÓN Y UI: planeta cámara con diafragma y cajas de detección ---------- */
  'vision-ui'(nd) {
    const R = nd.R;
    const surf = superficie(nd, {modo:'tec', c:['#0d1a06', '#25420f', '#9ACD32', '#d9ff7a'], escala:1.8, ciudad:.6, luces:'#d9ff7a', atm:'#b6ff4a', atmK:1.5});
    // objetivo de cámara que asoma del planeta y siempre te mira
    const lente = new THREE.Group(); nd.sitio.add(lente);
    const negro = metalM(0x101410, {roughness:.5}), cromo = metalM(0xdfe6d8, {roughness:.18});
    const aros = [[1.0, .1, cromo], [.93, .16, negro], [.8, .05, brilloM(0x9ACD32, 1.2)], [.74, .12, negro]];
    aros.forEach(([r, g, m], j) => { const a = new THREE.Mesh(new THREE.TorusGeometry(R*r*.62, R*g*.62, 12, 96), m); a.position.z = R*(.92 + j*.05); lente.add(a); });
    const tubo = new THREE.Mesh(new THREE.CylinderGeometry(R*.62, R*.66, R*.4, 64, 1, true).rotateX(Math.PI/2), negro); tubo.position.z = R*.8; lente.add(tubo);
    // diafragma: 9 hojas que se abren y cierran
    const hojaGeo = new THREE.ShapeGeometry(new THREE.Shape([new THREE.Vector2(0, 0), new THREE.Vector2(R*.38, -R*.04), new THREE.Vector2(R*.42, R*.16), new THREE.Vector2(R*.08, R*.2)]));
    const hojaM = new THREE.MeshStandardMaterial({color:0x1d2418, metalness:.6, roughness:.35, side:THREE.DoubleSide});
    const hojas = Array.from({length:9}, (_, j) => { const piv = new THREE.Group(), q = j/9*6.283; piv.rotation.z = q; piv.position.z = R*1.02 + j*.004;
      const hoja = new THREE.Mesh(hojaGeo, hojaM); hoja.position.x = R*.34; piv.add(hoja); lente.add(piv); return hoja; });
    // vidrio con reflejos y un fondo que brilla
    const fondo = new THREE.Mesh(new THREE.CircleGeometry(R*.5, 48), new THREE.ShaderMaterial({transparent:true, depthWrite:false, uniforms:{uT:{value:0}, uA:{value:0}},
      vertexShader:`varying vec2 vU; void main(){vU=uv; gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}`,
      fragmentShader:`uniform float uT,uA; varying vec2 vU; void main(){ vec2 p=vU-.5; float r=length(p)*2.; float a=atan(p.y,p.x);
        float aro=smoothstep(.04,0.,abs(fract(r*4.-uT*.6)-.5)-.4); vec3 c=mix(vec3(.02,.06,.01),vec3(.6,1.,.2),pow(1.-r,3.)*(.5+uA))+vec3(.5,.9,.2)*aro*.25*(1.-r);
        float flare=smoothstep(.03,0.,abs(sin(a*3.+uT*.2)))*(1.-r)*.3; gl_FragColor=vec4(c+flare,1.); }`}));
    fondo.position.z = R*.98; lente.add(fondo);
    const vidrio = new THREE.Mesh(new THREE.SphereGeometry(R*.62, 48, 16, 0, 6.283, 0, .5), new THREE.MeshPhysicalMaterial({color:0xbfffd0, metalness:0, roughness:.02, transmission:.9, transparent:true, opacity:.25, clearcoat:1}));
    vidrio.rotation.x = Math.PI/2; vidrio.position.z = R*.62; lente.add(vidrio);
    const destello = halo('#eaffc0', R*.5, .6); destello.position.set(-R*.2, R*.22, R*1.25); lente.add(destello);
    // cajas de detección que aparecen sobre cosas del planeta
    const ETQ = ['botón 0.98', 'texto 0.95', 'ícono 0.91', 'menú 0.88', 'campo 0.97', 'imagen 0.93', 'tabla 0.90', 'enlace 0.86'];
    const cajaTex = ETQ.map(e => canvasTex(256, 200, (g) => { g.strokeStyle = '#c6ff5a'; g.lineWidth = 6; g.strokeRect(6, 40, 244, 154);
      for (const [x, y] of [[6, 40], [250, 40], [6, 194], [250, 194]]) { g.fillStyle = '#c6ff5a'; g.fillRect(x - 9, y - 9, 18, 18); }
      g.fillStyle = '#c6ff5a'; g.fillRect(6, 4, 170, 34); g.fillStyle = '#0d1a06'; g.font = '700 22px "JetBrains Mono", monospace'; g.fillText(e, 14, 29); }));
    const cajas = [];
    // fotogramas que orbitan: lo que ya vio
    const marcos = Array.from({length:6}, (_, j) => { const m = new THREE.Mesh(new THREE.PlaneGeometry(R*.5, R*.34), new THREE.MeshBasicMaterial({map:cajaTex[j], transparent:true, opacity:.55, blending:THREE.AdditiveBlending, depthWrite:false, side:THREE.DoubleSide}));
      nd.sitio.add(m); return {m, fase:j/6*6.283}; });
    let proxCaja = 0;
    return (t, dt, act) => { surf.rotation.y += dt*.05;
      lente.lookAt(camera.position);
      const abre = .5 + .5*Math.sin(t*(.6 + act*1.8)), cierre = act > .3 ? .15 + abre*.55 : .55 + abre*.35;
      hojas.forEach(h => { h.rotation.z = -(1 - cierre)*1.1; h.position.x = R*(.2 + cierre*.32); });
      fondo.material.uniforms.uT.value = t; fondo.material.uniforms.uA.value = act;
      destello.material.opacity = .35 + .3*Math.sin(t*1.7);
      if (t > proxCaja && cajas.length < (act > .3 ? 7 : 3)) { proxCaja = t + (act > .3 ? .5 : 1.6);
        const sp = new THREE.Sprite(new THREE.SpriteMaterial({map:cajaTex[Math.floor(Math.random()*ETQ.length)], transparent:true, depthWrite:false, depthTest:false}));
        nd.sitio.worldToLocal(v1.copy(camera.position)).normalize(); v1.add(v2.set(Math.random() - .5, Math.random() - .5, Math.random() - .5).multiplyScalar(1.6)).normalize();
        sp.position.copy(v1).multiplyScalar(R*1.08); nd.sitio.add(sp); cajas.push({sp, nace:t, tam:R*(.35 + Math.random()*.3)}); }
      for (let j = cajas.length - 1; j >= 0; j--) { const c = cajas[j], e = t - c.nace, k = Math.min(1, e*5);
        c.sp.scale.set(c.tam*(1.6 - .6*k), c.tam*.78*(1.6 - .6*k), 1); c.sp.material.opacity = (e < 2.2 ? 1 : Math.max(0, 1 - (e - 2.2)*2))*(Math.sin(e*40) > -.6 || e > .4 ? 1 : 0);
        if (e > 2.8) { nd.sitio.remove(c.sp); c.sp.material.dispose(); cajas.splice(j, 1); } }
      marcos.forEach((o, j) => { const q = t*(.15 + act*.3) + o.fase; o.m.position.set(Math.cos(q)*R*2.1, Math.sin(q*1.3)*R*.5, Math.sin(q)*R*2.1); o.m.lookAt(camera.position); });
    };
  },

  /* ---------- CÓDIGO RÁPIDO: planeta-átomo con acelerador de partículas ---------- */
  'codigo-rapido'(nd) {
    const R = nd.R;
    const surf = superficie(nd, {modo:'lava', c:['#1c0d05', '#4a2410', '#ff9a3c', '#fff0c0'], escala:2.6, atm:'#ffb060', atmK:1.7});
    // acelerador: un toro ancho con bobinas, por dentro corren paquetes de luz
    const acel = new THREE.Group(); acel.rotation.set(.5, 0, .25); nd.eje.add(acel);
    const rA = R*1.85;
    acel.add(new THREE.Mesh(new THREE.TorusGeometry(rA, R*.09, 12, 160), new THREE.MeshPhysicalMaterial({color:0xffd9b0, metalness:.2, roughness:.1, transmission:.6, transparent:true, opacity:.35})));
    const bob = new THREE.InstancedMesh(new THREE.TorusGeometry(R*.14, R*.035, 6, 16), metalM(0xb87333, {roughness:.25}), 48), m4 = new THREE.Matrix4(), q4 = new THREE.Quaternion();
    for (let j = 0; j < 48; j++) { const q = j/48*6.283; q4.setFromAxisAngle(v2.set(0, 0, 1), q).multiply(new THREE.Quaternion().setFromAxisAngle(v1.set(1, 0, 0), Math.PI/2));
      m4.compose(v1.set(Math.cos(q)*rA, Math.sin(q)*rA, 0), q4, v2.set(1, 1, 1)); bob.setMatrixAt(j, m4); }
    acel.add(bob);
    // detectores: dos cilindros con luces donde chocan los paquetes
    const detectores = [0, Math.PI].map(q => { const d = new THREE.Group(); d.position.set(Math.cos(q)*rA, Math.sin(q)*rA, 0); d.rotation.z = q;
      d.add(new THREE.Mesh(new THREE.CylinderGeometry(R*.15, R*.15, R*.22, 16).rotateZ(Math.PI/2).rotateY(Math.PI/2), metalM(0x8a8f9a)));
      const luz = halo('#fff2c8', R*.9, .0); d.add(luz); acel.add(d); return luz; });
    const NP = 6, paquetes = Array.from({length:NP}, (_, j) => { const p = new THREE.Group(); const cabeza = halo(j % 2 ? '#7fd8ff' : '#ffcc66', R*.5, 1); p.add(cabeza);
      const cola = new THREE.Mesh(new THREE.ConeGeometry(R*.07, R*1.1, 8, 1, true).rotateZ(Math.PI/2).translate(-R*.55, 0, 0), aditivo(j % 2 ? '#7fd8ff' : '#ffcc66', .6)); p.add(cola);
      acel.add(p); return {p, fase:j/NP*6.283, dir:j % 2 ? -1 : 1}; });
    // dos órbitas de electrones cruzadas, rapidísimas
    const electrones = [[1.2, .9], [-1.0, -.5]].map(([rx, ry]) => { const g = new THREE.Group(); g.rotation.set(rx, ry, 0); nd.eje.add(g);
      g.add(new THREE.Mesh(new THREE.TorusGeometry(R*1.35, .05, 4, 120), aditivo('#ffd9a0', .35)));
      const e = halo('#ffffff', R*.35, 1); g.add(e); return {g, e}; });
    // estela de código detrás del planeta
    const glifos = '01{}=>;()[]fn';
    const texG = glifos.split('').map(c => canvasTex(64, 64, (g) => { g.fillStyle = '#ffd9a0'; g.font = '700 46px "JetBrains Mono", monospace'; g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillText(c, 32, 34); }));
    const estela = Array.from({length:40}, () => { const sp = new THREE.Sprite(new THREE.SpriteMaterial({map:texG[Math.floor(Math.random()*texG.length)], transparent:true, blending:THREE.AdditiveBlending, depthWrite:false}));
      nd.orbita?.add(sp); return {sp, vida:Math.random()}; });
    let q = 0;
    return (t, dt, act) => { surf.rotation.y += dt*.4; const v = 1 + act*2.5; q += dt*2.2*v;
      paquetes.forEach(o => { const a = o.dir*q + o.fase; o.p.position.set(Math.cos(a)*rA, Math.sin(a)*rA, 0); o.p.rotation.z = a + (o.dir > 0 ? Math.PI/2 : -Math.PI/2); });
      detectores.forEach((l, j) => { const golpe = Math.max(0, Math.sin(q*3 + j*1.5)); l.material.opacity = Math.pow(golpe, 8)*(.6 + act); });
      electrones.forEach((o, j) => { const a = t*(5 + j*2)*v; o.e.position.set(Math.cos(a)*R*1.35, Math.sin(a)*R*1.35, 0); o.g.rotation.y += dt*.3; });
      // los glifos nacen en el planeta y quedan atrás en la órbita
      nd.sitio.getWorldPosition(v1); estela.forEach(o => { o.vida += dt*(.5 + act*.6); if (o.vida >= 1) { o.vida = 0; o.p0 = nd.orbita.worldToLocal((o.p0 ?? new THREE.Vector3()).copy(v1)).add(v2.set((Math.random() - .5)*R, (Math.random() - .5)*R, (Math.random() - .5)*R)); }
        if (!o.p0) { o.sp.visible = false; return; } o.sp.visible = true; o.sp.position.copy(o.p0); o.sp.scale.setScalar(R*.3*(1 - o.vida)); o.sp.material.opacity = (1 - o.vida)*.85; });
    };
  },

  /* ---------- CRÍTICO RÁPIDO: escudo hexagonal bajo lluvia de impactos ---------- */
  'critico-rapido'(nd) {
    const R = nd.R;
    const surf = superficie(nd, {modo:'placas', c:['#1a0405', '#5a1012', '#ff6a5a', '#fff'], escala:2.2, ciudad:1, luces:'#ff8a7a', atm:'#ff3b3b', atmK:1.3});
    // escudo: geodésico de celdas hexagonales que se encienden donde pega algo
    const NC = 240, dirs = fib(NC), Rs = R*1.38;
    const celda = new THREE.InstancedMesh(new THREE.CircleGeometry(R*.15, 6), new THREE.ShaderMaterial({transparent:true, depthWrite:false, blending:THREE.AdditiveBlending, side:THREE.DoubleSide,
      vertexShader:`attribute float aK; varying float vK; varying vec2 vU; void main(){ vK=aK; vU=uv; gl_Position=projectionMatrix*modelViewMatrix*instanceMatrix*vec4(position,1.); }`,
      fragmentShader:`varying float vK; varying vec2 vU; void main(){ float r=length(vU-.5)*2.; float borde=smoothstep(.72,.95,r); gl_FragColor=vec4(vec3(1.,.28,.22)*(borde*(.18+vK*1.6)+vK*.55*(1.-r)),1.); }`}), NC);
    const aK = new Float32Array(NC); celda.geometry.setAttribute('aK', new THREE.InstancedBufferAttribute(aK, 1));
    const m4 = new THREE.Matrix4(), q4 = new THREE.Quaternion(), uno = new THREE.Vector3(1, 1, 1), ZZ = new THREE.Vector3(0, 0, 1);
    dirs.forEach((d, j) => { q4.setFromUnitVectors(ZZ, d); m4.compose(v1.copy(d).multiplyScalar(Rs), q4, uno); celda.setMatrixAt(j, m4); });
    nd.eje.add(celda);
    // anillos de alarma que pulsan en el ecuador
    const alarmas = [0, 1, 2].map(j => { const a = new THREE.Mesh(new THREE.RingGeometry(Rs*1.02, Rs*1.05, 128), aditivo('#ff3b3b', 0)); a.rotation.x = -Math.PI/2; nd.eje.add(a); return {a, fase:j/3}; });
    // meteoros-crítica: vienen de lejos y revientan contra el escudo
    const meteoros = [], chispas = [], meteoroGeo = new THREE.SphereGeometry(R*.07, 8, 6), meteoroM = brilloM(0xffb0a0, 2);
    const nuevo = () => { const d = fib(1)[0].set(Math.random() - .5, Math.random() - .5, Math.random() - .5).normalize();
      const m = new THREE.Mesh(meteoroGeo, meteoroM); const cola = new THREE.Mesh(new THREE.ConeGeometry(R*.06, R*1.2, 8, 1, true).rotateX(-Math.PI/2).translate(0, 0, -R*.6), aditivo('#ff6a5a', .55));
      m.add(cola); nd.eje.add(m); meteoros.push({m, d, t:0}); };
    let prox = 0;
    return (t, dt, act) => { surf.rotation.y += dt*.06; celda.rotation.y += dt*.03;
      for (let j = 0; j < NC; j++) aK[j] *= Math.pow(.12, dt);
      if (t > prox) { prox = t + (act > .3 ? .18 : .9); nuevo(); }
      for (let j = meteoros.length - 1; j >= 0; j--) { const o = meteoros[j]; o.t += dt*(act > .3 ? 1.6 : 1);
        const dist = Rs + R*4*(1 - Math.min(1, o.t)); o.m.position.copy(o.d).multiplyScalar(dist); o.m.lookAt(v1.set(0, 0, 0).applyMatrix4(nd.eje.matrixWorld));
        if (o.t >= 1) { nd.eje.remove(o.m); meteoros.splice(j, 1);
          v2.copy(o.d).applyAxisAngle(UP, -celda.rotation.y);
          dirs.forEach((d, k) => { const c = d.dot(v2); if (c > .9) aK[k] = Math.max(aK[k], (c - .9)*10); });
          const f = halo('#ffd0c0', R*1.1, 1); f.position.copy(o.d).multiplyScalar(Rs); nd.eje.add(f); chispas.push({f, v:1}); } }
      celda.geometry.attributes.aK.needsUpdate = true;
      for (let j = chispas.length - 1; j >= 0; j--) { const c = chispas[j]; c.v -= dt*2.5; c.f.material.opacity = Math.max(0, c.v); c.f.scale.setScalar(R*(1.1 + (1 - c.v)*1.4)); if (c.v <= 0) { nd.eje.remove(c.f); c.f.material.dispose(); chispas.splice(j, 1); } }
      alarmas.forEach(o => { const k = (t*(.4 + act*.8) + o.fase) % 1; o.a.scale.setScalar(1 + k*.8); o.a.material.opacity = (1 - k)*(.25 + act*.5); });
    };
  },

  /* ---------- MECÁNICO Y TESTS: planeta de robots en miniatura ---------- */
  mecanico(nd) {
    const R = nd.R;
    const surf = superficie(nd, {modo:'tec', c:['#20242f', '#2a3040', '#323a52', '#46508a'], escala:4, ciudad:.35, luces:'#9fb0ff', atm:'#8c9cff', atmK:1.1});
    const mundo = new THREE.Group(); surf.add(mundo);
    // caminos: 6 círculos máximos con franjas
    const caminos = [[0, 1, 0], [1, 0, 0], [0, 0, 1], [1, 1, 0], [0, 1, 1], [1, 0, -1]].map(n => { const N = new THREE.Vector3(...n).normalize();
      const u = new THREE.Vector3().crossVectors(N, Math.abs(N.y) < .9 ? UP : new THREE.Vector3(1, 0, 0)).normalize(), w = new THREE.Vector3().crossVectors(N, u);
      const via = new THREE.Mesh(new THREE.TorusGeometry(R*1.002, R*.022, 3, 200), new THREE.MeshStandardMaterial({color:0x22263a, roughness:.9}));
      via.quaternion.setFromUnitVectors(ZZ_, N); mundo.add(via);
      const raya = new THREE.Mesh(new THREE.TorusGeometry(R*1.0045, R*.003, 3, 200), brilloM(0x9fb0ff, .8)); raya.quaternion.copy(via.quaternion); mundo.add(raya);
      return {u, w}; });
    const enCamino = (c, a, alto, out) => out.copy(c.u).multiplyScalar(Math.cos(a)).addScaledVector(c.w, Math.sin(a)).multiplyScalar(R + alto);
    // edificios: fábricas, hangares, torres de ensamblaje y bases de carga, lejos de los caminos
    const lejosDeCaminos = d => caminos.every(c => Math.abs(d.dot(v1.crossVectors(c.u, c.w))) > .07);
    const sitios = fib(220).filter(lejosDeCaminos);
    const piezas = {
      fabrica: unir([[new THREE.BoxGeometry(.16, .07, .11).translate(0, .035, 0), 0x3b4260], [new THREE.BoxGeometry(.17, .012, .12).translate(0, .072, 0), 0x596284],
        [new THREE.CylinderGeometry(.012, .016, .09, 8).translate(.05, .1, .03), 0x596284], [new THREE.BoxGeometry(.12, .015, .002).translate(0, .04, .056), 0xffd27a]]),
      hangar: unir([[new THREE.CylinderGeometry(.06, .06, .16, 16, 1, false, 0, Math.PI).rotateZ(Math.PI/2).rotateY(Math.PI/2), 0x4c5677], [new THREE.BoxGeometry(.1, .05, .002).translate(0, .025, .08), 0x9fd0ff]]),
      torre: unir([[new THREE.CylinderGeometry(.02, .03, .2, 6).translate(0, .1, 0), 0x6c7699], [new THREE.BoxGeometry(.11, .012, .012).translate(.04, .19, 0), 0xffb35a], [new THREE.BoxGeometry(.004, .07, .004).translate(.09, .155, 0), 0x9aa3c0]]),
      carga: unir([[new THREE.CylinderGeometry(.05, .05, .006, 20).translate(0, .003, 0), 0x2a3047], [new THREE.RingGeometry(.03, .045, 20).rotateX(-Math.PI/2).translate(0, .007, 0), 0x5dff8a]]),
      antena: unir([[new THREE.CylinderGeometry(.004, .006, .14, 6).translate(0, .07, 0), 0xcfd6ea], [new THREE.SphereGeometry(.025, 10, 6, 0, 6.283, 0, 1.2).rotateX(Math.PI).translate(0, .15, 0), 0xe8ecf8]]),
    };
    const tipos = Object.keys(piezas), mallas = {};
    tipos.forEach(k => { mallas[k] = new THREE.InstancedMesh(piezas[k], new THREE.MeshStandardMaterial({vertexColors:true, metalness:.4, roughness:.5, emissive:0x111522}), sitios.length); mallas[k].count = 0; mundo.add(mallas[k]); });
    const m4 = new THREE.Matrix4(), q4 = new THREE.Quaternion(), q5 = new THREE.Quaternion(), esc = new THREE.Vector3();
    sitios.forEach((d, j) => { const k = tipos[j % 9 < 4 ? 0 : j % 9 < 6 ? 1 : j % 9 < 7 ? 2 : j % 9 < 8 ? 3 : 4], mm = mallas[k];
      q4.setFromUnitVectors(UP, d).multiply(q5.setFromAxisAngle(UP, Math.random()*6.28)); m4.compose(v1.copy(d).multiplyScalar(R*.998), q4, esc.setScalar(R*(.45 + Math.random()*.35))); mm.setMatrixAt(mm.count++, m4); });
    // robots: 7 tipos inspirados en las familias de robots de Isaac (humanoide, cuadrúpedo, AMR, brazo, oruga, dron, mecha)
    const ROB = {
      humanoide: [[new THREE.BoxGeometry(.03, .04, .02).translate(0, .055, 0), 0xdfe4f2], [new THREE.BoxGeometry(.022, .018, .02).translate(0, .087, 0), 0x2a2f45], [new THREE.BoxGeometry(.016, .004, .002).translate(0, .089, .011), 0x7fd8ff],
        [new THREE.BoxGeometry(.01, .035, .01).translate(-.008, .018, 0), 0x9aa3c0], [new THREE.BoxGeometry(.01, .035, .01).translate(.008, .018, 0), 0x9aa3c0], [new THREE.BoxGeometry(.008, .035, .008).translate(-.021, .055, 0), 0x9aa3c0], [new THREE.BoxGeometry(.008, .035, .008).translate(.021, .055, 0), 0x9aa3c0]],
      cuadrupedo: [[new THREE.BoxGeometry(.03, .016, .06).translate(0, .035, 0), 0xf2c14e], [new THREE.BoxGeometry(.02, .012, .016).translate(0, .042, .036), 0x2a2f45], [new THREE.BoxGeometry(.012, .003, .002).translate(0, .043, .045), 0x7fd8ff],
        ...[[-1, -1], [1, -1], [-1, 1], [1, 1]].map(([x, z]) => [new THREE.BoxGeometry(.006, .03, .006).translate(x*.014, .014, z*.022), 0x3b4260])],
      amr: [[new THREE.BoxGeometry(.05, .016, .04).translate(0, .014, 0), 0x3d7bf6], [new THREE.CylinderGeometry(.008, .008, .01, 10).translate(0, .027, 0), 0x111111], [new THREE.BoxGeometry(.05, .003, .04).translate(0, .023, 0), 0xdfe4f2],
        ...[[-1, -1], [1, -1], [-1, 1], [1, 1]].map(([x, z]) => [new THREE.CylinderGeometry(.007, .007, .006, 10).rotateZ(Math.PI/2).translate(x*.026, .007, z*.014), 0x111111])],
      brazo: [[new THREE.CylinderGeometry(.018, .022, .012, 12).translate(0, .006, 0), 0x2a2f45], [new THREE.BoxGeometry(.01, .05, .01).rotateZ(.4).translate(-.008, .034, 0), 0xff8205], [new THREE.BoxGeometry(.008, .04, .008).rotateZ(-.7).translate(.012, .065, 0), 0xff8205], [new THREE.BoxGeometry(.012, .008, .008).translate(.027, .075, 0), 0x2a2f45]],
      oruga: [[new THREE.BoxGeometry(.05, .02, .03).translate(0, .022, 0), 0x6b8e23], [new THREE.BoxGeometry(.056, .014, .009).translate(0, .007, .018), 0x1b1b1b], [new THREE.BoxGeometry(.056, .014, .009).translate(0, .007, -.018), 0x1b1b1b], [new THREE.BoxGeometry(.004, .004, .03).translate(.012, .045, 0), 0xcfd6ea], [new THREE.BoxGeometry(.012, .01, .01).translate(.012, .036, 0), 0x2a2f45]],
      dron: [[new THREE.BoxGeometry(.02, .008, .02).translate(0, .09, 0), 0xdfe4f2], ...[[-1, -1], [1, -1], [-1, 1], [1, 1]].map(([x, z]) => [new THREE.CylinderGeometry(.012, .012, .002, 12).translate(x*.018, .094, z*.018), 0x7fd8ff]), [new THREE.BoxGeometry(.004, .004, .004).translate(0, .083, 0), 0xff5a4a]],
      mecha: [[new THREE.BoxGeometry(.05, .04, .04).translate(0, .085, 0), 0x7A8CF0], [new THREE.BoxGeometry(.035, .004, .002).translate(0, .095, .021), 0xff5a4a], [new THREE.BoxGeometry(.014, .065, .016).translate(-.016, .032, 0), 0x3b4260], [new THREE.BoxGeometry(.014, .065, .016).translate(.016, .032, 0), 0x3b4260], [new THREE.BoxGeometry(.012, .012, .05).translate(.032, .09, .01), 0x2a2f45]],
    };
    const robotM = new THREE.MeshStandardMaterial({vertexColors:true, metalness:.35, roughness:.45, emissive:0x0b0e18});
    const grupos = Object.entries(ROB).map(([tipo, partes], ti) => { const n = tipo === 'brazo' ? 24 : tipo === 'dron' ? 40 : 46;
      const im = new THREE.InstancedMesh(unir(partes), robotM, n); mundo.add(im);
      const bots = Array.from({length:n}, (_, j) => ({c:caminos[(j + ti) % caminos.length], a:Math.random()*6.283, vel:(Math.random() < .5 ? -1 : 1)*(.04 + Math.random()*.05), carril:(Math.random() - .5)*R*.03, fase:Math.random()*6.28,
        fijo:tipo === 'brazo' ? sitios[(j*7 + 3) % sitios.length] : null}));
      return {tipo, im, bots}; });
    const tan = new THREE.Vector3(), arriba = new THREE.Vector3(), lado = new THREE.Vector3(), mr = new THREE.Matrix4(), sR = new THREE.Vector3(R*.85, R*.85, R*.85);
    // luces de trabajo: soldaduras que titilan en las fábricas
    const NS = 14, solda = Array.from({length:NS}, (_, j) => { const f = halo('#ffd9a0', R*.1, 0); const d = sitios[(j*13) % sitios.length]; f.position.copy(d).multiplyScalar(R*1.03); mundo.add(f); return f; });
    return (t, dt, act) => { surf.rotation.y += dt*.03; const vel = 1 + act*2.2;
      grupos.forEach(g => { g.bots.forEach((b, j) => {
        if (b.fijo) { arriba.copy(b.fijo); q4.setFromUnitVectors(UP, arriba).multiply(q5.setFromAxisAngle(UP, t*(1 + act*3) + b.fase)); m4.compose(v1.copy(arriba).multiplyScalar(R*1.0), q4, sR); g.im.setMatrixAt(j, m4); return; }
        b.a += dt*b.vel*vel; enCamino(b.c, b.a, 0, v1); arriba.copy(v1).normalize();
        tan.copy(b.c.u).multiplyScalar(-Math.sin(b.a)).addScaledVector(b.c.w, Math.cos(b.a)).multiplyScalar(Math.sign(b.vel)).normalize();
        lado.crossVectors(arriba, tan); v1.addScaledVector(lado, b.carril);
        const salto = g.tipo === 'humanoide' || g.tipo === 'cuadrupedo' ? Math.abs(Math.sin(t*9*vel + b.fase))*R*.006 : g.tipo === 'dron' ? R*(.02 + .01*Math.sin(t*2 + b.fase)) : 0;
        v1.addScaledVector(arriba, salto);
        mr.makeBasis(lado, arriba, tan); q4.setFromRotationMatrix(mr); m4.compose(v1, q4, sR); g.im.setMatrixAt(j, m4); });
        g.im.instanceMatrix.needsUpdate = true; });
      solda.forEach((f, j) => { f.material.opacity = Math.random() < (act > .3 ? .5 : .15) ? .9 : 0; });
    };
  },
  /* ---------- GENÉRICO: un agente sin piel propia (otro equipo) recibe un mundo de su color ---------- */
  generico(nd) {
    const R = nd.R, pal = paleta(nd.color);
    const modo = ['gas', 'roca', 'placas', 'tec'][[...nd.id].reduce((s, c) => s + c.charCodeAt(0), 0) % 4];
    const surf = superficie(nd, {modo, c:pal, escala:2, ciudad:.6, luces:pal[2], atm:nd.color, semilla:nd.id.length*7});
    const anillo = new THREE.Mesh(new THREE.RingGeometry(R*1.5, R*1.9, 128), new THREE.MeshBasicMaterial({color:nd.color, transparent:true, opacity:.28, side:THREE.DoubleSide, depthWrite:false}));
    anillo.rotation.x = -Math.PI/2 + .3; nd.eje.add(anillo);
    return (t, dt, act) => { surf.rotation.y += dt*(.05 + act*.1); anillo.material.opacity = .22 + act*.2; };
  },
};

/** Arma la piel de un agente. `a`: {id, color, cerebros?}; `opc.radio`: el radio del orbe en Lince; `opc.orbita`: el grupo que no gira con el planeta. */
function piel(a, opc) {
  const R = a.id === 'hermes' ? 17 : a.id === 'codigo-rapido' || a.id === 'segundo-cerebro' ? 9 : 13;
  const sitio = new THREE.Group(), eje = new THREE.Group(); eje.rotation.z = .35; sitio.add(eje);
  sitio.scale.setScalar(opc.radio*1.45/13);
  const u = {uTime:{value:0}, uSol:{value:new THREE.Vector3()}};
  const nd = {id:a.id, color:a.color, R, sitio, eje, mats:[], orbita:opc.orbita, cerebros:a.cerebros ?? [], u};
  U = u;
  let anima;
  try { anima = (CONSTRUIR[a.id] ?? CONSTRUIR.generico)(nd); }
  catch (e) { console.warn('piel', a.id, e); for (const o of [...sitio.children]) if (o !== eje) sitio.remove(o); eje.clear(); nd.mats.length = 0; anima = CONSTRUIR.generico(nd); }
  U = null;
  return {grupo:sitio, nd, alto:R*1.45/13*1.25,
    anima(t, dt, act, sol) { u.uTime.value = t; u.uSol.value.copy(sol); for (const m of nd.mats) m.uniforms.uAct.value = act;
      try { anima(t, dt, act); } catch (e) { console.warn('piel', a.id, e); anima = () => {}; } }, // una piel rota se queda quieta, no tumba la escena
    soltar() { sitio.traverse(o => { if (o.isCSS2DObject) o.element.remove(); o.geometry?.dispose(); for (const m of [o.material].flat()) { if (m?.map && m.map !== glow) m.map.dispose(); m?.dispose(); } }); sitio.removeFromParent(); }};
}
/* Superficie de sol viva para el núcleo del Director: granulación que hierve más rápido cuando dirige. */
const SOL_F = `uniform float uTime,uAct; varying vec3 vP; varying vec3 vN; varying vec3 vW; ${NOISE}
void main(){ float t=uTime*(.12+uAct*.25);
 float n=fbm(vP*5.+vec3(t,t*.7,-t)); float g=fbm(vP*14.-vec3(t*2.));
 vec3 c=mix(vec3(1.,.55,.12),vec3(1.,.92,.62),smoothstep(-.4,.6,n)); c+=vec3(1.,.8,.4)*smoothstep(.35,.8,g)*.5;
 float fr=pow(1.-max(dot(normalize(vN),normalize(cameraPosition-vW)),0.),2.); c=mix(c,vec3(1.,.42,.08),fr*.7);
 gl_FragColor=vec4(c*1.25,1.);
 #include <colorspace_fragment>
}`;
function sol() { const mat = new THREE.ShaderMaterial({vertexShader:VERT, fragmentShader:SOL_F, uniforms:{uTime:{value:0}, uAct:{value:0}}});
  return {mat, anima(t, act) { mat.uniforms.uTime.value = t; mat.uniforms.uAct.value = act; }}; }
return {piel, sol, propia: id => id in CONSTRUIR && id !== 'generico'};
}
