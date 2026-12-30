import {t,registerLabels,setLanguage} from './i18n'
import {page as webPage,resetPage,webKey} from './html'
import { invoke } from '@tauri-apps/api/core'
import {actions,bind,documentView,resetDesk,snapshot} from './desk'
import {settings} from './settings'
import { studio,dispose,sleepStudio } from './studio'
import { listen } from '@tauri-apps/api/event'


const el = <T extends HTMLElement=HTMLElement>(s:string)=>document.querySelector<T>(s)!
const icons:Record<string,string>={
 grid:'M3 3H21V21H3ZM3 12H21M12 3V21M4 4H11V11H4ZM13 13H20V20H13Z',
 open:'M13 4H20V11M20 4L10 14M9 5H5Q4 5 4 6V19Q4 20 5 20H18Q19 20 19 19V15',
 folder:'M3 7V5H10L12 8H21V19H3ZM3 11H21',
 theme:'M12 3A9 9 0 1 1 12 21A9 9 0 1 1 12 3ZM12 3V21A9 9 0 0 0 12 3',
 close:'M6 6L18 18M18 6L6 18'
}
for(const b of document.querySelectorAll('button')){
 b.setAttribute('aria-label',b.title)
 if(icons[b.id])b.innerHTML='<svg viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round" fill="none"><path d="'+icons[b.id]+'"/></svg>'
}
const plane=el('#plane'),bar=el('header'),msg=el('#message'),video=el<HTMLVideoElement>('video')
let id=0,seq=0,page=0,pages=1,x=0,y=0,z=1,w=1,h=1,fit=true,url='',pdf=false,quality=1,full=false,timer=0,refine=0
let image:HTMLImageElement|undefined
function wake(){
 actions.classList.remove('quiet');bar.classList.remove('quiet')
 clearTimeout(timer)
 timer=window.setTimeout(()=>{bar.classList.add('quiet');actions.classList.add('quiet')},2000)
}
function message(s=''){msg.textContent=s;msg.hidden=!s}
function clear(){
 clearTimeout(timer);stopClock();resetPage();video.onerror=video.onloadedmetadata=video.ontimeupdate=null;
 document.body.classList.remove("photo");resetDesk();dispose();++seq;clearTimeout(refine)
 image?.removeAttribute('src');image=undefined;plane.replaceChildren()
 if(url)URL.revokeObjectURL(url)
 url=''
 video.pause();video.removeAttribute('src');video.load();video.hidden=true
 el('#pages').hidden=true;el('#scale').hidden=false;el('#grid').hidden=false
 el('#meta').textContent=el('#badge').textContent=''
}
function draw(){
 if(!image)return
 if(fit){z=Math.min(plane.clientWidth/w,plane.clientHeight/h,1);x=y=0}
 image.style.width=w+'px';image.style.height=h+'px'
 image.style.transform='translate(-50%,-50%) translate('+x+'px,'+y+'px) scale('+z+')'
 el('#actual').classList.toggle('on',!fit&&z===1)
 el('#fit').classList.toggle('on',fit)
}
function size(n:number){return n>=1048576?(n/1048576).toFixed(2)+' MiB':(n/1024).toFixed(1)+' KiB'}
let test=false
async function trace(detail:any){
 if(test)await invoke('probe',{id,detail:JSON.stringify(detail)})
}
function problem(e:unknown){void invoke("present",{id});message(t(String(e)));void trace({error:String(e)})}
async function proof(m:any,start:number){
 void invoke("present",{id})
 if(!test)return
 const name=el('#name').textContent
 const info:any={name,format:m.format,cache:!!m.cached,ms:performance.now()-start,mode:m.mode,videoCleared:!video.hasAttribute('src')}
 if(m.desk||m.card){info.view=!!document.querySelector('article')||!!m.card;await trace(info);return}
 const c=snapshot(),ctx=c.getContext('2d')!
 const rgba=ctx.getImageData(0,0,c.width,c.height).data
 info.dim=[c.width,c.height];info.pixel=[...rgba.slice(0,4)]
 if(m.mesh||m.float||name==='alpha.png'){
 let filled=0,transparent=0
 for(let i=3;i<rgba.length;i+=4){if(rgba[i])filled++;else transparent++}
 info.filled=filled;info.transparent=transparent
 info.webgl=!!plane.querySelector('canvas')?.getContext('webgl2')
 const blob=await new Promise<Blob>((resolve,reject)=>c.toBlob(b=>b?resolve(b):reject('PNG'),'image/png'))
 info.png=Array.from(new Uint8Array(await blob.slice(0,8).arrayBuffer())).join(',')==='137,80,78,71,13,10,26,10'
 const bmp=await createImageBitmap(blob);ctx.clearRect(0,0,c.width,c.height);ctx.drawImage(bmp,0,0);bmp.close()
 const pixels=ctx.getImageData(0,0,c.width,c.height).data
 let alpha=0;for(let i=3;i<pixels.length;i+=4)if(!pixels[i])alpha++
 info.alphaPreserved=alpha===transparent
 }
 if(m.mesh)info.bounds=JSON.parse(document.querySelector('aside')!.dataset.bounds||'[]')
 if(name==='inspect.obj'||name==='inspect.exr'||name==='inspect.stp'){
  const hash=()=>{const c=snapshot(),arr=c.getContext('2d')!.getImageData(0,0,c.width,c.height).data;return arr.reduce((a,b)=>(a*31+b)>>>0,0)}
  const a=hash()
  if(m.mesh){
   el('#rim').click();const b=hash()
   const s=el<HTMLSelectElement>('aside select');s.selectedIndex=4;s.dispatchEvent(new Event('change'));info.variants=[a,b,hash()]
  }else{el('#zebra').click();info.variants=[a,hash()]}
 }
 if(m.video){info.time=video.currentTime
  if(['inspect.mp4','inspect.mov','inspect.webm'].includes(name!)){
   const seek=async(dir:number)=>{const done=new Promise<void>(r=>video.addEventListener('seeked',()=>r(),{once:true}));step(dir);await done;return video.currentTime}
   video.pause();info.steps=[video.currentTime,await seek(1),await seek(-1)];info.paused=video.paused
  }
 }
 if(image){
 const box=image.getBoundingClientRect()
 info.clearance=[box.top-bar.getBoundingClientRect().bottom,actions.getBoundingClientRect().top-box.bottom]
 }
 if(name===el('#name').textContent)await trace(info)
 if(name==='test-close.jpg'&&test&&name===el('#name').textContent)el('#close').click()
 if(name==='wall.png'){
 deskKey(new KeyboardEvent('keydown',{code:'KeyG'}))
 const req=id
 const tick=()=>{if(req!==id)return;const loaded=[...document.querySelectorAll<HTMLImageElement>('section img')].filter(i=>i.naturalWidth).length;if(loaded>=8&&[...document.querySelectorAll<HTMLImageElement>('section img')].filter(i=>i.naturalWidth&&i.nextElementSibling?.textContent?.includes('-grid.')).length===8)void trace({wall:loaded,items:[...document.querySelectorAll<HTMLImageElement>('section img')].filter(i=>i.naturalWidth).map(i=>i.nextElementSibling?.textContent)});else setTimeout(tick,100)}
 tick()
 }
}
async function load(first=false,original=false,level=1){
 const start=performance.now();const ticket=++seq,req=id
 const valid=()=>ticket===seq&&req===id
 let next=''
 try{
 const packet=await invoke<ArrayBuffer>('preview',{id:req,full:original,first,page,zoom:level})
 if(!valid())return
 const bytes=new Uint8Array(packet), split=bytes.indexOf(10)
 const m=JSON.parse(new TextDecoder().decode(bytes.subarray(0,split)))
 if(!await invoke<boolean>('latest',{id:req})||!valid())return
 el('#badge').textContent=m.format
 if(m.desk){el('#scale').hidden=el('#grid').hidden=true;el('#meta').textContent=size(m.size);await documentView(plane,m,packet.slice(split+1),valid);if(valid()){message();await proof(m,start)}return}
 if(m.mesh||m.float||m.card){
 el('#scale').hidden=el('#grid').hidden=true
 el('#meta').textContent=[m.float?m.width+' × '+m.height:'',m.mode,size(m.size),m.cached?t('缓存'):''].filter(Boolean).join(' · ')
 if(m.card){message(t(m.card));await proof(m,start);return}
 await studio(plane,req,m,packet.slice(split+1),valid)
 if(valid()){message();await proof(m,start)}
 return
 }
 if(m.video){
 el('#scale').hidden=el('#grid').hidden=true
 video.hidden=false
 video.onloadedmetadata=()=>{if(valid()){void invoke('present',{id});el('#meta').textContent=video.videoWidth+' × '+video.videoHeight+'   ·   '+size(m.size);message()}}
 video.ontimeupdate=()=>{if(valid()&&video.currentTime>0.08){video.ontimeupdate=null;void proof(m,start).catch(problem)}};video.muted=test;video.onerror=()=>{if(valid())problem(t('当前 WebView2 无法播放此编码'))}
 video.crossOrigin='anonymous';video.src='http://media.localhost/'+req
 startClock(m.period);video.play().catch(()=>{if(valid()&&!video.error)message()})
 return
 }
 const img=new Image()
 next=URL.createObjectURL(new Blob([packet.slice(split+1)],{type:m.mime}))
 img.src=next
 await img.decode()
 const iw=m.width||img.naturalWidth,ih=m.height||img.naturalHeight
 if(m.format==='AVIF'&&!original&&Math.max(iw,ih)>4096){
 const scale=4096/Math.max(iw,ih)
 const c=new OffscreenCanvas(Math.max(1,Math.round(iw*scale)),Math.max(1,Math.round(ih*scale)))
 c.getContext('2d')!.drawImage(img,0,0,c.width,c.height)
 URL.revokeObjectURL(next);next=URL.createObjectURL(await c.convertToBlob());img.src=next;await img.decode()
 }
 if(!valid()||!await invoke<boolean>('latest',{id:req})||!valid())return
 if(url)URL.revokeObjectURL(url)
 url=next;next='';image=img;plane.replaceChildren(img)
 pdf=m.format==='PDF';quality=level;full=original
 if(!pdf||level===1){w=iw;h=ih}
 pages=m.pages;el('#pages').hidden=pages<=1
 el('output').textContent=(page+1)+' / '+pages
 el<HTMLButtonElement>('#prev').disabled=page===0
 el<HTMLButtonElement>('#next').disabled=page+1>=pages
 el('#meta').textContent=[iw+' × '+ih,m.mode,size(m.size),m.thumbnail?t('嵌入预览'):''].filter(Boolean).join('   ·   ')
 document.body.classList.add("photo");draw();message()
 if(m.thumbnail)void load(false,original);else await proof(m,start)
 }catch(e){if(valid()&&String(e)!=='已取消')problem(e)}
 finally{if(next)URL.revokeObjectURL(next)}
}
function toggleFit(value:boolean){
 if(!image)return
 fit=value;z=1;x=y=0;draw()
 if(!fit&&!full&&!pdf&&Math.max(w,h)>4096)void load(false,true)
}
plane.onwheel=e=>{
 if(!image)return
 e.preventDefault();fit=false
 const next=Math.min(32,Math.max(.005,z*Math.exp(-e.deltaY*.0016)))
 const rect=plane.getBoundingClientRect();const a=e.clientX-rect.left-rect.width/2,b=e.clientY-rect.top-rect.height/2
 x=a-(a-x)*next/z;y=b-(b-y)*next/z;z=next;draw()
 clearTimeout(refine)
 if(pdf&&z>quality)refine=window.setTimeout(()=>void load(false,false,Math.min(8,Math.ceil(z))),180)
}
plane.onpointerdown=e=>{if(image&&e.button===0)plane.setPointerCapture(e.pointerId)}
plane.onpointermove=e=>{if(plane.hasPointerCapture(e.pointerId)&&(e.buttons&1)){fit=false;x+=e.movementX;y+=e.movementY;draw()}}
plane.ondblclick=()=>toggleFit(!fit)
el('#info').onmousedown=e=>{if(!e.button)void invoke('drag')}
el('#actual').onclick=()=>toggleFit(false)
el('#fit').onclick=()=>toggleFit(true)
el('#grid').onclick=()=>document.body.classList.toggle('check')
function setTheme(dark:boolean){document.body.classList.toggle('dark',dark);el('#theme').title=dark?t('使用 Mist'):t('使用 Graphite')}
el('#theme').onclick=()=>{const dark=!document.body.classList.contains('dark');setTheme(dark);void invoke('theme',{dark})}
for(const reveal of [false,true])el(reveal?'#folder':'#open').onclick=()=>void invoke('external',{id,reveal}).catch(problem)
function turn(n:number){
 if(page+n<0||page+n>=pages)return
 clearTimeout(refine);page+=n;fit=true;void load()
}
el('#prev').onclick=()=>turn(-1)
el('#next').onclick=()=>turn(1)
const closeView=()=>void invoke('dismiss',{id})
el('#close').onclick=closeView
const deskKey=bind(()=>id,problem)
let clock=0,framePeriod=1/30
function stopClock(){if(clock)video.cancelVideoFrameCallback(clock);clock=0}
function startClock(period?:number){
 stopClock();framePeriod=period||1/30
 if(period)return
 let last=-1,number=0
 const sample:VideoFrameRequestCallback=(_,m)=>{
  const diff=(m.mediaTime-last)/(m.presentedFrames-number)
  if(last>=0&&diff>=1/240&&diff<.2&&!video.seeking&&!video.paused)framePeriod=diff
  last=m.mediaTime;number=m.presentedFrames;clock=video.requestVideoFrameCallback(sample)
 }
 clock=video.requestVideoFrameCallback(sample)
}
function step(direction:number){
 video.pause()
 if(Number.isFinite(video.duration))video.currentTime=Math.max(0,Math.min(video.duration,video.currentTime+direction*framePeriod))
}
window.onkeydown=e=>{
 if(document.querySelector('.preferences')){if(e.key==='Escape')closeView();return}
 if(!video.hidden&&['Comma','Period'].includes(e.code)){e.preventDefault();step(e.code==='Comma'?-1:1);return}
 if(webKey(e)||deskKey(e))return
 wake()
 if(e.key==='Escape')closeView()
 if(!video.hidden&&e.code==='Space'){e.preventDefault();if(video.paused)void video.play();else video.pause()}
 if(!video.hidden&&e.code==='KeyM')video.muted=!video.muted
 if(pdf&&e.key==='ArrowRight')turn(1)
 if(pdf&&e.key==='ArrowLeft')turn(-1)
}
window.onmousemove=wake;window.onresize=draw
type Control={Language:boolean}|{Sleep:number}|{Grid:number}|{OpenOrSwitch:{request_id:number,path:string,dark:boolean}}|{Hide:{request_id:number}}|{Theme:boolean}
registerLabels()
listen<Control>('control',({payload:p})=>{
 if('Grid' in p){if(p.Grid===id){deskKey(new KeyboardEvent('keydown',{code:'KeyG'}));void invoke('present',{id})}return}
 if('Language' in p){
  setLanguage(p.Language?'en-US':'zh-CN')
  setTheme(document.body.classList.contains('dark'))
  document.querySelector('.preferences')?.dispatchEvent(new Event('locale'))
  return
 }
 if('Theme' in p){setTheme(p.Theme);return}
 if('Sleep' in p){if(p.Sleep===id){clear();sleepStudio();void invoke('hidden',{id})}return}
 if('Hide' in p){
  if(p.Hide.request_id<id)return
  ++seq;clearTimeout(timer);clearTimeout(refine);stopClock();video.pause();resetPage();resetDesk()
  id=p.Hide.request_id;message();return
 }
 void invoke<string>('language').then(lang=>{if(lang!==document.documentElement.lang){setLanguage(lang);setTheme(document.body.classList.contains('dark'))}})
 const v=p.OpenOrSwitch
 if(v.request_id<id)return
 el('#folder').hidden=el('#open').hidden=v.path==='::settings'
 clear();id=v.request_id;page=0;pages=1;pdf=false;fit=true;full=false
 el('#name').textContent=v.path.split(/[\\/]/).pop()!
 setTheme(v.dark);
 if(/\.html?$/i.test(v.path)){
  clearTimeout(timer);bar.classList.remove('quiet')
  actions.hidden=el('#scale').hidden=el('#grid').hidden=true
  el('#badge').textContent='HTML';message()
  const req=id
  webPage(plane,id,el('#name').textContent!,test,()=>void invoke('present',{id:req}),problem,closeView)
  return
 }
 actions.hidden=v.path==='::settings';if(actions.hidden){message();el('#scale').hidden=el('#grid').hidden=true;el('#name').textContent=t('Pick · 设置');wake();void invoke('present',{id});void settings(plane);return}message(t('正在载入…'));wake();void load(true)
}).then(async()=>{setLanguage(await invoke<string>('language'));test=await invoke<boolean>('testing');await invoke('start')}).catch(problem)

