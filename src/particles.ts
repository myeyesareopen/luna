import {
  WebGLRenderer,
  Scene,
  OrthographicCamera,
  BufferGeometry,
  Float32BufferAttribute,
  Points,
  ShaderMaterial,
  AdditiveBlending,
} from 'three';

// Every point lives on a deforming ring, orbital shell or a diffuse field of stars.
// Motion and projection happen on the GPU. The host only updates time and color.
const vertex = `
attribute vec4 seed;
uniform float time;
uniform float density;
uniform float energy;
uniform float thinking;
varying float light;
varying float heat;
varying float depth;
void main(){
 float a=seed.x*6.2831853;
 float b=seed.y;
 float t=time;
 float kind=seed.z;
 float noise=seed.w;
 float u=a+t*.22;
 vec3 p;
 if(kind<.5){
  float lat=asin(2.*b-1.);
  float r=.635+.02*sin(a*4.+t+lat*3.);
  p=r*vec3(cos(u)*cos(lat),sin(lat),sin(u)*cos(lat));
  light=(.25+.75*pow(noise,3.))*(.5+.5*cos(p.z*3.));
 }else if(kind<1.5){
  float c=b*2.-1.;
  float phase=a+t*.52;
  float r=.615+sin(a*3.+t*.67)*.051+c*.075;
  p=vec3(cos(phase)*r,sin(phase)*r,.12*c);
  p.yz=mat2(.57,.82,-.82,.57)*p.yz;
  p.y+=.15*sin(phase*2.+t*.72+c*.68)+.065*c;
  p.z+=.08*sin(c*5.+t);
  light=(1.-abs(c)*.72)*(.32+.68*noise);
 }else if(kind<2.5){
  float f=floor(b*4.);
  float angle=u*(mod(f,2.)*2.-1.)+f*.42;
  float r=.747+.029*sin(2.*angle+t)+.052*(fract(b*4.)-.5);
  p=vec3(r*cos(angle),r*sin(angle),0.);
  float q=.34+.17*f+.07*sin(t*.4);
  p.yz=mat2(q,sqrt(1.-q*q),-sqrt(1.-q*q),q)*p.yz;
  float k=1.27*f+t*.12;
  p.xy=mat2(cos(k),sin(k),-sin(k),cos(k))*p.xy;
  light=(.25+.75*pow(.5+.5*cos(a*3.-t*1.6),2.))*(.42+.58*noise);
 }else{
  float r=.67+.285*b+.025*sin(t+a*2.);
  p=vec3(cos(u)*r,sin(u)*r,.25);
  light=(1.-b)*(.4+.6*sin(3.*t+a*22.));
 }
 p.xy=mat2(.91,.415,-.415,.91)*p.xy;
 p.xy*=1.+.017*sin(t*1.2);
 float wave=sin(a*3.+t*3.1+b*1.6)+.35*cos(a*5.-t*2.);
 p.xy*=1.+energy*.0075*wave;
 float spin=thinking*(.38*sin(t*1.35)+.4*p.z);
 p.xy=mat2(cos(spin),sin(spin),-sin(spin),cos(spin))*p.xy;
 light*=1.+energy*(.78+wave*.24);
 heat=clamp(.48+p.x*.47-p.y*.66+.1*sin(t+u*3.),0.,1.);
 heat=mix(heat,.85,thinking*.52);
 depth=.79+p.z*.40;
 gl_Position=vec4(p.xy,0.,1.);
 gl_PointSize=density*((kind>2.5?1.5:1.04)+noise*noise*1.46+step(.988,noise)*2.6);
}`;
const fragment = `
varying float light;
varying float heat;
varying float depth;
uniform float tint;
void main(){
 float d=length(gl_PointCoord-.5)*2.;
 float a=1.-smoothstep(.04,1.,d);
 vec3 cyan=vec3(.23,1.,.98);
 vec3 violet=vec3(.72,.39,1.);
 vec3 col=mix(cyan,violet,heat);
 if(tint>.5)col=mix(col,vec3(1.,.57,.14),.80);
 if(tint>1.5)col=vec3(1.,.34,.4);
 if(tint>2.5)col=vec3(.25,1.,.74);
 gl_FragColor=vec4(col+vec3(.19)*a,a*max(light,0.)*depth);
}`;
export function renderOrb(
  canvas: HTMLCanvasElement,
  state: () => { mood: string; running: boolean; still: boolean; energy: number; travel: number },
) {
  const renderer = new WebGLRenderer({
    canvas,
    alpha: true,
    antialias: false,
    powerPreference: 'low-power',
  });
  let side = 224;
  renderer.setSize(side, side, false);
  renderer.setClearColor(0, 0);
  const scene = new Scene(),
    cam = new OrthographicCamera(-1, 1, 1, -1, 0.1, 10);
  cam.position.z = 2;
  const geo = new BufferGeometry(),
    data: number[] = [];
  let rnd = 1234;
  function rand() {
    rnd = (rnd * 16807) % 2147483647;
    return rnd / 2147483647;
  }
  for (const [kind, n] of [1500, 1580, 1200, 180].entries()) {
    for (let i = 0; i < n; i++)
      data.push(i / n, kind === 0 ? (i * 0.61803398875) % 1 : rand(), kind, rand());
  }
  geo.setAttribute(
    'position',
    new Float32BufferAttribute(new Float32Array((data.length / 4) * 3), 3),
  );
  geo.setAttribute('seed', new Float32BufferAttribute(data, 4));
  const uniforms = {
    time: { value: 0 },
    density: { value: 1.52 },
    tint: { value: 0 },
    energy: { value: 0 },
    thinking: { value: 0 },
  };
  const mat = new ShaderMaterial({
    vertexShader: vertex,
    fragmentShader: fragment,
    uniforms,
    transparent: true,
    depthWrite: false,
    blending: AdditiveBlending,
  });
  const cloud = new Points(geo, mat);
  cloud.frustumCulled = false;
  scene.add(cloud);
  let last = 0,
    id = 0,
    previous = '';
  const motion = window.matchMedia('(prefers-reduced-motion: reduce)');
  function render(t: number) {
    const { mood, running, still, energy, travel } = state();
    const active = travel > 0 || mood === 'busy' || mood === 'hover';
    const resolution = travel > 0 ? 640 : 224;
    if (
      running &&
      !document.hidden &&
      ((!still && !motion.matches && t - last >= 1000 / (active ? 55 : 19) - 2) ||
        previous !== mood ||
        side !== resolution)
    ) {
      if (side !== resolution) {
        side = resolution;
        renderer.setSize(side, side, false);
      }
      const dt = Math.min(0.1, (t - last) / 1000);
      const freeze = still || motion.matches;
      if (!freeze) uniforms.time.value += dt * (travel ? 1 + travel * 0.2 : active ? 2.1 : 1);
      uniforms.density.value = side * ((1 - travel) * (1.52 / 224) + travel * (3.05 / 640));
      uniforms.energy.value = energy;
      const thinking = mood === 'thinking' ? 1 : 0;
      uniforms.thinking.value +=
        (thinking - uniforms.thinking.value) * (freeze ? 1 : 1 - Math.exp(-dt / 0.16));
      uniforms.tint.value = mood === 'wait' ? 1 : mood === 'error' ? 2 : mood === 'done' ? 3 : 0;
      previous = mood;
      last = t;
      renderer.render(scene, cam);
    }
    id = requestAnimationFrame(render);
  }
  render(performance.now());
  return () => {
    cancelAnimationFrame(id);
    geo.dispose();
    mat.dispose();
    renderer.dispose();
  };
}
