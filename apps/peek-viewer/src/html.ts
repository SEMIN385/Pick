import {t} from './i18n'
import {invoke} from '@tauri-apps/api/core'

const bar=document.createElement('div')
bar.id='htmlTools'
bar.hidden=true
bar.innerHTML='<div><button title="切换视图 (V)">画面</button><button title="查看源码 (V)">源码</button></div><span></span><button title="仅本次页面，允许网站访问网络。仅对可信文件启用。"></button>'
document.querySelector('#scale')!.before(bar)
const [render,source,network]=bar.querySelectorAll('button')
const status=bar.querySelector('span')!
const screens=document.createElement('div')
screens.id='screens'
const sizes=[[0,0],[390,844],[844,390]]
let selected=0
function layout(){
 if(!frame)return
 const [w,h]=sizes[selected],box=frame.parentElement!
 const ratio=w?Math.min(1,(box.clientWidth-12)/w,(box.clientHeight-12)/h):1
 Object.assign(frame.style,{position:'absolute',left:'50%',top:'50%',width:w?w+'px':'100%',height:h?h+'px':'100%',transform:'translate(-50%,-50%) scale('+ratio+')',outline:'1px solid var(--line)'})
 Array.from(screens.children).forEach((b,i)=>b.classList.toggle('on',selected===i))
}
for(const [i,label] of ['自适应桌面','竖屏 390×844','横屏 844×390'].entries()){
 const b=document.createElement('button');b.textContent=label;b.title=label;b.onclick=()=>{selected=i;layout()};screens.append(b)
}
bar.insertBefore(screens,status)
window.addEventListener('resize',layout)
let serial=0,frame:HTMLIFrameElement|undefined
let running=0,mode=true,online=false
export function resetPage(){
 serial++
 frame?.remove()
 frame=undefined
 if(running)void invoke('invalidate',{id:running})
 running=0;window.onmessage=null
 bar.hidden=true;document.body.classList.remove('webpage')
}
export function webKey(e:KeyboardEvent){
 if(!running||e.ctrlKey||e.metaKey||e.altKey||e.code!=='KeyV')return false
 ;(mode?source:render).click()
 return true
}
function highlight(text:string){
 const pre=document.createElement('pre')
 let pos=0,count=0
 for(const match of text.matchAll(/<\/?[a-zA-Z][\w:-]*/g)){
  if(++count>8000)break
  const start=match.index!
  const tag=document.createElement('span')
  tag.textContent=match[0];pre.append(text.slice(pos,start),tag);pos=start+match[0].length
 }
 pre.append(text.slice(pos));return pre
}
export function page(host:HTMLElement,id:number,name:string,test:boolean,ready:()=>void,problem:(e:unknown)=>void,close:()=>void){
 running=id;online=false;selected=0
 bar.hidden=false;document.body.classList.add('webpage')
 async function switchMode(view:boolean){
  const token=++serial
  mode=view
  frame?.remove();frame=undefined;window.onmessage=null;host.replaceChildren()
  render.classList.toggle('on',mode);source.classList.toggle('on',!mode)
  status.textContent=online?t('已联网'):t('离线隔离')
  network.textContent=online?t('断开网络'):t('允许联网')
  screens.hidden=network.hidden=!mode
  try{
   await invoke('invalidate',{id})
   if(serial!==token)return
   if(!mode){
    const text=await invoke<string>('source_text',{id})
    if(token!==serial)return
    const pre=highlight(text);host.replaceChildren(pre);ready()
    if(test)await invoke('probe',{id,detail:JSON.stringify({sourceOK:!host.querySelector('iframe')&&pre.textContent===text&&text.includes('canvas')})})
    return
   }
   const url=await invoke<string>('page_url',{id,online})
   if(token!==serial)return
   const panel=document.createElement('iframe')
   frame=panel;panel.title=name
   panel.setAttribute('sandbox','allow-scripts allow-same-origin allow-pointer-lock allow-modals')
   panel.referrerPolicy='no-referrer'
   panel.onload=()=>{
    if(token!==serial)return
    ready()
    if(test)void invoke('probe',{id,detail:JSON.stringify({frameLoaded:true,origin:location.origin})})
    if(test&&name!=='index.html')void invoke('probe',{id,detail:JSON.stringify({name,view:true})})
   }
   window.onmessage=e=>{
    if(token!==serial||e.source!==panel.contentWindow||e.origin!==new URL(url).origin)return
    if(e.data==='peek:v')webKey(new KeyboardEvent('keydown',{code:'KeyV'}))
    if(e.data==='peek:esc')close()
    if(test&&e.data?.debug)void invoke('probe',{id,detail:JSON.stringify(e.data)})
    if(test&&e.data?.type==='peek:canvas'){
     const dims=sizes.map((_,i)=>{(screens.children[i] as HTMLButtonElement).click();return [panel.clientWidth,panel.clientHeight]})
     void invoke('probe',{id,detail:JSON.stringify({name,...e.data,dims})}).then(()=>{if(serial===token){
       if(e.data.game){(screens.children[1] as HTMLButtonElement).click();panel.contentWindow?.postMessage('peek:test-v',e.origin)}
       else source.click()
     }})
    }
   }
   
   panel.src=url;host.append(panel);layout()
  }catch(e){if(token===serial){problem(e);ready()}}
 }
 source.onclick=()=>void switchMode(false)
 render.onclick=()=>void switchMode(true)
 network.onclick=e=>{if(e.isTrusted){online=!online;void switchMode(true)}}
 void switchMode(true)
}
