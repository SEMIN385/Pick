import {t as localize} from '../src/i18n.ts'
import * as T from 'three'
import {OrbitControls} from 'three/addons/controls/OrbitControls.js'
import {STLLoader} from 'three/addons/loaders/STLLoader.js'
import {PLYLoader} from 'three/addons/loaders/PLYLoader.js'
import {OBJLoader} from 'three/addons/loaders/OBJLoader.js'
import {MTLLoader} from 'three/addons/loaders/MTLLoader.js'
import {FBXLoader} from 'three/addons/loaders/FBXLoader.js'
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js'
const decode=b=>new TextDecoder().decode(b)
function cad(data){
 const n=new DataView(data).getUint32(4,true)
 const parts=JSON.parse(decode(new Uint8Array(data,8,n)))
 let offset=8+Math.ceil(n/4)*4
 const group=new T.Group()
 for(const part of parts){
 const g=new T.BufferGeometry()
 for(const [field,len,Type] of [['position',part.p,Float32Array],['normal',part.n,Float32Array],['index',part.i,Uint32Array]]){
 if(!len)continue
 const a=new T.BufferAttribute(new Type(data,offset,len),field==='index'?1:3);offset+=4*len
 if(field==='index')g.setIndex(a);else g.setAttribute(field,a)
 }
 if(!part.n)g.computeVertexNormals()
 const mat=c=>new T.MeshStandardMaterial({color:c?new T.Color(...c):0xb9c2ce,side:T.DoubleSide})
 const materials=[mat(part.color)]
 for(const f of part.faces||[]){let i=0;if(f.color)i=materials.push(mat(f.color))-1;g.addGroup(f.first*3,(f.last-f.first+1)*3,i)}
 const obj=new T.Mesh(g,g.groups.length?materials:materials[0]);obj.name=part.name||'';group.add(obj)
 }return group
}
async function model(format,bytes,asset,urls){
 const manager=new T.LoadingManager(),deps=new Map()
 manager.setURLModifier(url=>{
 if(/^(blob:|data:)/.test(url))return url
 const key=decodeURIComponent(url.replace(/^\.\//,''))
 if(!deps.has(key))throw Error('未授权的外部资源 '+key)
 return deps.get(key)
 })
 async function add(name){
 if(!name||/^(blob:|data:)/.test(name))return
 const key=decodeURIComponent(name.replace(/^\.\//,''))
 const url=URL.createObjectURL(new Blob([await asset(key,true)]));urls.push(url);deps.set(key,url)
 }
 switch(format){
 case 'STEP':case 'IGS':case 'IGES':return cad(bytes)
 case 'GLTF':case 'GLB':{
 if(format==='GLTF'){const j=JSON.parse(decode(bytes));for(const f of [...j.buffers||[],...j.images||[]])await add(f.uri)}
 return (await new GLTFLoader(manager).parseAsync(bytes,'')).scene
 }
 case 'FBX':return new FBXLoader(manager).parse(bytes,'')
 case 'OBJ':{
 const text=decode(bytes),mtl=text.match(/^mtllib\s+(.+)$/m)?.[1].trim()
 const loader=new OBJLoader(manager)
 if(mtl)try{
 const src=decode(await asset(mtl.replace(/^\.\//,''),true))
 for(const [,name]of src.matchAll(/^(?:map_\w+|bump)\s+(.+)$/gmi))await add(name.trim())
 const m=new MTLLoader(manager).parse(src,'');loader.setMaterials(m)
 }catch{}
 return loader.parse(text)
 }
 default:{
 const geo=(format==='PLY'?new PLYLoader():new STLLoader()).parse(bytes)
 if(!geo.attributes.normal)geo.computeVertexNormals()
 return new T.Mesh(geo,new T.MeshStandardMaterial({vertexColors:!!geo.attributes.color,side:T.DoubleSide}))
 }
 }
}
function release(obj){
 obj.traverse(o=>{o.geometry?.dispose()
 for(const m of [o.material].flat().filter(Boolean)){for(const v of Object.values(m))if(v?.isTexture){v.dispose();v.image?.close?.()}m.dispose()}
 })
}
// Keep at most one small self-contained GLB. No path-only cache hits.
let retained,warm
function drop(){if(warm){release(warm.obj);warm=undefined}}
function reuse(data){
 if(!warm||warm.bytes.byteLength!==data.byteLength)return
 const v=new Uint8Array(data)
 for(let i=0;i<v.length;i++)if(warm.bytes[i]!==v[i])return
 const old=warm;warm=undefined;old.obj.position.copy(old.origin)
 return old.obj
}
export function sleep(){drop();if(retained){retained.dispose();retained.forceContextLoss();retained=undefined}}
export async function mount(host,tools,m,data,asset,signal){
 const urls=[]
 let obj,renderer,controls,texture,observer,origin
 const extras=[]
 function cleanup(){
 controls?.dispose();observer?.disconnect()
 if(obj){obj.traverse(o=>{if(o.userData.originalMat)o.material=o.userData.originalMat})
 obj.removeFromParent()
 if(origin&&m.format==='GLB'&&data.byteLength<=8*1024*1024&&renderer){
 drop();warm={obj,origin,bytes:new Uint8Array(data)}
 }else release(obj)
 obj=undefined
 }
 extras.forEach(x=>x.dispose());texture?.dispose()
 if(renderer){renderer.setRenderTarget(null);renderer.renderLists.dispose();renderer.domElement.remove()}
 urls.forEach(u=>URL.revokeObjectURL(u))
 }
 signal.addEventListener('abort',cleanup,{once:true})
 try{
 const scene=new T.Scene()
 let cam,resize=()=>{}
 const draw=()=>{if(!signal.aborted&&renderer)renderer.render(scene,cam)}
 if(m.mesh){
 obj=(m.format==='GLB'&&reuse(data))||await model(m.format,data,asset,urls)
 if(signal.aborted){cleanup();return}
 const box=new T.Box3().setFromObject(obj,true),d=box.getSize(new T.Vector3()),span=Math.max(...d)
 if(!Number.isFinite(span)||span<=0)throw Error("模型无有效几何")
 origin=obj.position.clone();obj.position.sub(box.getCenter(new T.Vector3()))
 const pivot=new T.Group();pivot.scale.setScalar(2/span);pivot.add(obj);scene.add(pivot)
 cam=new T.PerspectiveCamera(38,1,.01,200);cam.position.set(2.6,1.85,3.5)
 let vertices=0,tri=0
 obj.traverse(o=>{if(o.isMesh){o.userData.originalMat=o.material;vertices+=o.geometry.attributes.position.count;tri+=Math.floor((o.geometry.index?.count??o.geometry.attributes.position.count)/3)}})
 if(!vertices)throw Error('空模型')
 const lights=[];for(const [x,y,z,i] of [[3,4,5,2.1],[-4,1,1,1.1],[0,2,-5,1.8]]){const l=new T.DirectionalLight(0xffffff,i);lights.push(l);l.position.set(x,y,z);scene.add(l)}
 const fill=new T.HemisphereLight(0xffffff,0x707784,1.25);scene.add(fill)
 tools.innerHTML=localize('<select aria-label="材质"><option>原材质</option><option>素模</option><option>线框</option><option>法线</option><option>UV 棋盘格</option></select><button>重置</button><button id="rim">棚拍柔光</button><span></span>')
 const bounds=d.toArray().join(' × ')
 tools.dataset.bounds=JSON.stringify(d.toArray())
 tools.querySelector('span').textContent='W × H × D   '+bounds
 tools.querySelector('span').title=vertices+localize(' 点 · ')+tri+localize(' 面')
 let rim=false
 tools.querySelector('#rim').onclick=e=>{
  rim=!rim;fill.intensity=rim?.18:1.25
  lights.forEach((l,i)=>l.intensity=(rim?[.35,1,6]:[2.1,1.1,1.8])[i])
  e.target.textContent=rim?localize('硬轮廓光'):localize('棚拍柔光');draw()
 }
 extras.push(new T.MeshStandardMaterial({color:0xc7cbd2,side:T.DoubleSide}),new T.MeshBasicMaterial({wireframe:true,color:0x5188ce}),new T.MeshNormalMaterial({side:T.DoubleSide}))
 const uv=new T.ShaderMaterial({side:T.DoubleSide,vertexShader:'varying vec2 grid;void main(){grid=uv*12.;gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}',fragmentShader:'varying vec2 grid;void main(){vec2 cell=floor(grid);float k=mod(cell.x+cell.y,2.);gl_FragColor=vec4(mix(vec3(.12,.21,.33),vec3(.8,.91,1.),k),1.);}'})
 extras.push(uv)
 tools.querySelector('select').onchange=e=>{obj.traverse(o=>{if(o.isMesh)o.material=extras[e.target.selectedIndex-1]||o.userData.originalMat});draw()}
 tools.querySelector('button').onclick=()=>{controls.reset();draw()}
 resize=()=>{cam.aspect=host.clientWidth/host.clientHeight;cam.updateProjectionMatrix()}
 }else{
 cam=new T.OrthographicCamera(-1,1,1,-1,0,2);cam.position.z=1
 texture=new T.DataTexture(new Float32Array(data),m.width,m.height,T.RGBAFormat,T.FloatType)
 texture.needsUpdate=true
 const u={zebra:{value:false},src:{value:texture},ev:{value:0},tone:{value:0},channel:{value:0},pano:{value:false},rot:{value:new T.Vector2()},fov:{value:1},aspect:{value:1},ratio:{value:m.width/m.height}}
 const mat=new T.ShaderMaterial({uniforms:u,vertexShader:'varying vec2 coord;void main(){coord=uv;gl_Position=vec4(position.xy,0.,1.);}',fragmentShader:
 'varying vec2 coord;uniform sampler2D src;uniform float ev,aspect,ratio,fov;uniform bool pano,zebra;uniform vec2 rot;uniform int tone,channel;'+
 'void main(){vec2 q=coord*2.-1.;vec2 uv;if(pano){vec3 v=normalize(vec3(q.x*aspect*fov,q.y*fov,1.));float c=cos(rot.y),s=sin(rot.y);v.yz=mat2(c,s,-s,c)*v.yz;uv=vec2(fract(.5+(atan(v.x,v.z)+rot.x)/6.283185),.5-asin(clamp(v.y,-1.,1.))/3.141593);}else{q*=max(vec2(1.),vec2(aspect/ratio,ratio/aspect));if(max(abs(q.x),abs(q.y))>1.)discard;uv=.5+q*vec2(.5,-.5);}vec4 p=texture2D(src,uv);vec3 x=max(vec3(0.),p.rgb*exp2(ev));float lum=dot(x,vec3(.2126,.7152,.0722));if(channel>0&&channel<4)x=vec3(x[channel-1]);if(tone==0)x=(x*(2.51*x+.03))/(x*(2.43*x+.59)+.14);else if(tone==1)x=x/(1.+x);gl_FragColor=vec4(channel==4?vec3(p.a):pow(clamp(x,0.,1.),vec3(1./2.2)),1.);if(zebra&&lum>1.&&mod(gl_FragCoord.x+gl_FragCoord.y,12.)<5.)gl_FragColor.rgb=mix(gl_FragColor.rgb,vec3(1.,.18,.04),.55);}'})
 obj=new T.Mesh(new T.PlaneGeometry(2,2),mat);scene.add(obj)
 tools.innerHTML=localize('<label>EV <input type="range" min="-5" max="5" step=".1" value="0"><b>0.0</b></label><select aria-label="色调"><option>ACES</option><option>Reinhard</option><option>Linear</option></select><select aria-label="通道"><option>RGB</option><option>R</option><option>G</option><option>B</option><option>Alpha</option></select><button>360°</button><button id="zebra" aria-pressed="false">过曝斑马纹</button>')
 tools.querySelector('#zebra').onclick=e=>{u.zebra.value=!u.zebra.value;e.target.setAttribute('aria-pressed',String(u.zebra.value));draw()}
 const input=tools.querySelector('input')
 input.oninput=()=>{u.ev.value=+input.value;tools.querySelector('b').textContent=(+input.value).toFixed(1);draw()}
 input.ondblclick=()=>{input.value=0;input.oninput()}
 tools.querySelectorAll('select').forEach((s,i)=>s.onchange=()=>{u[i?'channel':'tone'].value=s.selectedIndex;draw()})
 tools.querySelector('button').onclick=e=>{u.pano.value=!u.pano.value;e.target.textContent=u.pano.value?'2D':'360°';draw()}
 host.addEventListener('pointermove',e=>{if(e.buttons&&u.pano.value){u.rot.value.x-=e.movementX*.006;u.rot.value.y=T.MathUtils.clamp(u.rot.value.y+e.movementY*.006,-1.57,1.57);draw()}},{signal})
 host.addEventListener('wheel',e=>{if(u.pano.value){u.fov.value=T.MathUtils.clamp(u.fov.value*Math.exp(e.deltaY*.001),.12,2);draw()}},{signal})
 resize=()=>u.aspect.value=host.clientWidth/host.clientHeight
 }
 renderer=retained??=new T.WebGLRenderer({alpha:true,antialias:true,preserveDrawingBuffer:true})
 const ratio=Math.min(devicePixelRatio,2)
 if(renderer.getPixelRatio()!==ratio)renderer.setPixelRatio(ratio)
 host.append(renderer.domElement)
 if(m.mesh){controls=new OrbitControls(cam,renderer.domElement);controls.update();controls.saveState();controls.addEventListener('change',draw)}
 let width=0,height=0
 const update=()=>{
 if(signal.aborted||width===host.clientWidth&&height===host.clientHeight)return
 width=host.clientWidth;height=host.clientHeight
 const size=renderer.getSize(new T.Vector2())
 if(size.x!==width||size.y!==height)renderer.setSize(width,height)
 resize();draw()
 }
 observer=new ResizeObserver(update);observer.observe(host);update()
 if(renderer.getContext().getError())throw Error("WebGL 渲染错误")
 return tools.textContent
 }catch(e){cleanup();throw e}
}
