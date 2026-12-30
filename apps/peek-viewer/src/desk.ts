import {t} from './i18n'
import {invoke} from '@tauri-apps/api/core'
const footer=document.createElement('footer')
footer.innerHTML='<button id="wall">网格 G</button><button id="copy">复制 PNG</button><label><input id="alpha" type="checkbox" checked>透明底</label><select aria-label="发送到"><option value="">发送到…</option></select>'
document.body.append(footer)
export const actions=footer
let font:FontFace|undefined
let epoch=0,urls:string[]=[],wall:HTMLElement|undefined
export function resetDesk(){
 if(font)document.fonts.delete(font)
 font=undefined
 if(wall){wall.remove();wall=undefined;void invoke('wall',{epoch:++epoch})}
 urls.forEach(URL.revokeObjectURL);urls=[]
}
export async function documentView(host:HTMLElement,m:any,bytes:ArrayBuffer,valid:()=>boolean){
 const box=document.createElement('article')
 host.append(box)
 if(m.desk==='font'){
 const face=await new FontFace('Sample',bytes).load()
 if(!valid())return
 font=face;document.fonts.add(face)
 const input=document.createElement('input')
 input.value=t('雾起山间  AaBb  Studio 0123')
 box.append(input)
 const samples=[64,42,28,18,13].map(px=>{const p=document.createElement('p');p.style.font=px+'px Sample';box.append(p);return p})
 const update=()=>samples.forEach(p=>p.textContent=input.value)
 input.oninput=update;update()
 }else{
 const text=new TextDecoder().decode(bytes)+(m.cut?t('\n… 已截断至 2 MiB'):'')
 const pre=document.createElement('pre');pre.textContent=/^(ZIP|7Z)$/i.test(m.format)?text.replace(/^.*$/m,t):text
 if(m.html){
 const b=document.createElement('button');b.textContent=t('Markdown / 源文')
 const content=document.createElement('div')
 const doc=new DOMParser().parseFromString(m.html,'text/html')
 doc.querySelectorAll('a,img,iframe,style,script,object').forEach(n=>n.replaceWith(n.textContent||n.getAttribute('alt')||''))
 content.append(...doc.body.childNodes);pre.hidden=true
 b.onclick=()=>{content.hidden=!content.hidden;pre.hidden=!pre.hidden};box.append(b,content)
 }
 box.append(pre)
 }
}
export function snapshot(){
 const src=document.querySelector<HTMLCanvasElement|HTMLVideoElement|HTMLImageElement>('#plane canvas, #plane img, video:not([hidden])')
 if(!src)throw Error(t('当前内容无法导出'))
 const c=document.createElement('canvas')
 c.width=src instanceof HTMLVideoElement?src.videoWidth:src instanceof HTMLImageElement?src.naturalWidth:src.width
 c.height=src instanceof HTMLVideoElement?src.videoHeight:src instanceof HTMLImageElement?src.naturalHeight:src.height
 const ctx=c.getContext('2d')!
 if(!footer.querySelector<HTMLInputElement>('#alpha')!.checked){ctx.fillStyle=getComputedStyle(document.body).backgroundColor;ctx.fillRect(0,0,c.width,c.height)}
 ctx.drawImage(src,0,0,c.width,c.height)
 return c
}
export function bind(current:()=>number,problem:(e:any)=>void){
 const select=footer.querySelector('select')!
 void refreshTargets().catch(problem)
 select.onchange=()=>{if(select.value)void invoke('launch',{id:current(),name:select.value}).catch(problem);select.selectedIndex=0}
 footer.querySelector<HTMLButtonElement>('#copy')!.onclick=async e=>{
 try{
 const c=snapshot()
 const blob=new Promise<Blob>((resolve,reject)=>c.toBlob(b=>b?resolve(b):reject(Error(t('PNG 导出失败'))),'image/png'))
 await navigator.clipboard.write([new ClipboardItem({'image/png':blob})])
 const b=e.target as HTMLButtonElement;b.textContent=t('已复制');setTimeout(()=>b.textContent=t('复制 PNG'),1400)
 }catch(e){problem(e)}
 }
 const toggle=async()=>{
 if(wall){resetDesk();return}
 const id=current(),token=++epoch
 const panel=wall=document.createElement('section')
 document.body.append(panel)
 await invoke('wall',{epoch:token})
 const names=await invoke<string[]>('folder',{id})
 if(epoch!==token)return
 const spacer=document.createElement('div');panel.append(spacer)
 const cols=Math.max(1,Math.floor(innerWidth/180)),height=170
 spacer.style.height=Math.ceil(names.length/cols)*height+'px'
 let start=-1,version=0,focus=0
 function refresh(){
 const first=Math.max(0,Math.floor(panel.scrollTop/height)-1)*cols
 if(start===first)return
 start=first
 const rev=++version
 spacer.replaceChildren();urls.forEach(URL.revokeObjectURL);urls=[]
 const cells=names.slice(first,first+cols*(Math.ceil(innerHeight/height)+3)).map((name,i)=>{
 const index=i+first,b=document.createElement('button')
 b.style.top=Math.floor(index/cols)*height+'px';b.style.left=index%cols*100/cols+'%';b.style.width=100/cols+'%'
 const img=new Image();img.alt=name.split('.').pop()||''
 const span=document.createElement('span');span.textContent=name;b.append(img,span);spacer.append(b)
 b.onclick=()=>void invoke('choose',{id,name}).catch(problem)
 b.onfocus=()=>focus=index
 return {name,img}
 })
 async function work(){while(cells.length&&rev===version&&epoch===token){
 const {name,img}=cells.shift()!
 try{
 let bytes=await invoke<ArrayBuffer>('tile',{id,name,epoch:token})
 if(rev!==version||epoch!==token)return
 if(new TextDecoder().decode(bytes.slice(0,5))==='VIDEO'){
 const clipId=new TextDecoder().decode(bytes.slice(5))
 const video=document.createElement('video')
 video.crossOrigin='anonymous';video.muted=true;video.preload='auto'
 try{
 await new Promise<void>((resolve,reject)=>{
 const timer=setTimeout(()=>reject(t('超时')),2500)
 video.onloadeddata=()=>{clearTimeout(timer);resolve()}
 video.onerror=()=>{clearTimeout(timer);reject(t('视频'))}
 video.src='http://media.localhost/'+id+'/'+clipId
 })
 if(rev!==version||epoch!==token)return
 const c=document.createElement('canvas');c.width=224;c.height=Math.max(1,Math.min(320,Math.round(224*video.videoHeight/video.videoWidth)))
 c.getContext('2d')!.drawImage(video,0,0,c.width,c.height)
 const blob=await new Promise<Blob>((resolve,reject)=>c.toBlob(b=>b?resolve(b):reject(),'image/jpeg',.82))
 bytes=await blob.arrayBuffer()
 await invoke('save_tile',{id,epoch:token,name,bytes:Array.from(new Uint8Array(bytes))})
 }finally{video.removeAttribute('src');video.load()}
 }
 if(rev!==version||epoch!==token)return
 const url=URL.createObjectURL(new Blob([bytes]));urls.push(url);img.src=url
 }catch{}
 }}
 void work();void work()
 }
 panel.onscroll=refresh;refresh()
 panel.tabIndex=0;panel.focus()
 panel.onkeydown=e=>{
 const delta:Record<string,number>={ArrowLeft:-1,ArrowRight:1,ArrowUp:-cols,ArrowDown:cols}
 if(!(e.key in delta))return
 e.preventDefault();focus=Math.min(names.length-1,Math.max(0,focus+delta[e.key]))
 panel.scrollTop=Math.max(0,Math.floor(focus/cols)*height-height)
 refresh();(spacer.children[focus-start] as HTMLElement)?.focus()
 }
 }
 footer.querySelector<HTMLButtonElement>('#wall')!.onclick=()=>void toggle().catch(problem)
 return (e:KeyboardEvent)=>{
 if(e.target instanceof HTMLInputElement&&e.key!=='Escape')return true
 if(e.code==='KeyG'||(wall&&e.key==='Escape')){e.preventDefault();void toggle().catch(problem);return true}
 return !!wall
 }
}

export async function refreshTargets(){
 const select=footer.querySelector('select')!
 const list=await invoke<string[]>('targets')
 select.options.length=1
 for(const n of list)select.add(new Option(n,n))
 select.hidden=!list.length
}
