import { invoke } from '@tauri-apps/api/core'
let controller=new AbortController()
export const tools=document.createElement('aside')
document.body.append(tools)
export function dispose(){controller.abort();controller=new AbortController();tools.replaceChildren();delete tools.dataset.bounds}
export function sleepStudio(){dispose();if(library)void library.then(m=>m.sleep()).catch(()=>{})}
let library:Promise<any>|undefined
export async function studio(host:HTMLElement,id:number,m:any,data:ArrayBuffer,valid:()=>boolean){
 const signal=controller.signal
 const asset=(name:string,local=false)=>invoke<ArrayBuffer>('asset',{id,name,local})
 const js=(bytes:BlobPart[])=>URL.createObjectURL(new Blob(bytes,{type:'text/javascript'}))
 if(!library){
 library=asset('scene.js').then(async source=>{
 const url=js([source]);try{return await import(/* @vite-ignore */url)}finally{URL.revokeObjectURL(url)}
 }).catch(e=>{library=undefined;throw e})
 }
 const module=await library
 if(!valid())return
 if(!m.cached&&['STEP','IGES','IGS'].includes(m.format)){
 const bar=document.createElement('progress');bar.max=100;bar.value=10;tools.replaceChildren(bar)
 const [source,code,wasm]=await Promise.all(['occt-import-js.js','cad-worker.js','occt-import-js.wasm'].map(n=>asset(n)))
 if(!valid())return
 const url=js([source,'\n',code]),worker=new Worker(url)
 try{
 data=await new Promise<ArrayBuffer>((resolve,reject)=>{
 signal.addEventListener('abort',()=>{worker.terminate();reject('已取消')},{once:true})
 worker.onmessage=e=>{if(typeof e.data==='number')bar.value=e.data;else if(typeof e.data==='string')reject(e.data);else resolve(e.data)}
 worker.onerror=e=>reject(e.message||'CAD worker error')
 worker.postMessage({wasm,model:data,format:m.format==='STEP'?'step':'iges'},[data,wasm])
 })
 }finally{worker.terminate();URL.revokeObjectURL(url)}
 if(!valid())return
 bar.value=90
 await invoke('put_mesh',data,{headers:{'x-id':String(id)}})
 }
 if(valid()&&await invoke('latest',{id})&&valid())await module.mount(host,tools,m,data,asset,signal)
}
