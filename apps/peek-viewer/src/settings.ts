import {t,setLanguage} from './i18n'
import {refreshTargets} from './desk'
import {invoke} from '@tauri-apps/api/core'
export async function settings(host:HTMLElement,draft?:Draft){
 const panel=document.createElement('article');host.append(panel);panel.className='preferences'
 panel.innerHTML=t('<h2>系统缩略图</h2><p>默认关闭。仅保存后为当前用户启用。已有其他处理程序的格式会锁定。</p><div></div><p role="status"></p><button data-op="save">保存所选</button><button data-op="refresh">刷新系统缩略图缓存</button><button data-op="clean">一键彻底反注册清理</button>')
 const box=panel.querySelector('div')!,status=panel.querySelector<HTMLElement>('[role=status]')!
 async function update(action:string){
 try{
 const selected=Array.from(box.querySelectorAll<HTMLInputElement>('input:checked'),i=>i.value)
 const rows=await invoke<{active:boolean,blocked:boolean,ext:string}[]>('settings',{action,selected})
 box.replaceChildren()
 for(const r of rows){
 const l=document.createElement('label'),input=document.createElement('input')
 input.type='checkbox';input.value=r.ext;input.checked=r.active;input.disabled=r.blocked
 l.style.cssText='display:block;padding:8px;border-bottom:1px solid var(--line)'
 l.append(input,' '+r.ext.toUpperCase()+(r.blocked?t(' · 已有处理程序'):''));box.append(l)
 }
 status.textContent=action==='list'?'':action==='refresh'?t('已通知 Windows 刷新'):t('已更新')
 }catch(e){status.textContent=t(String(e))}
 }
 panel.querySelectorAll('button').forEach(b=>b.onclick=()=>void update(b.dataset.op!))
 await update('list');await general(panel,draft)
}

type Row=[string,string]
type State={apps:Row[],lang:string,start:boolean,sandbox:boolean}
type Draft={rows:Row[],checked:boolean}
async function general(panel:HTMLElement,draft?:Draft){
 const form=document.createElement('div')
 panel.prepend(form)
 form.innerHTML=t('<h2>常规</h2><select aria-label="Language"><option value="zh-CN">简体中文</option><option value="en-US">English</option></select><label><input type="checkbox"> 开机静默自启</label><h2>快捷发送</h2><div class="rows"></div><button>添加软件</button><button>恢复默认探测</button><button class="save">保存设置</button><p role="status"></p>')
 const [add,reset,save]=form.querySelectorAll('button')
 const lang=form.querySelector('select')!,start=form.querySelector('input')!
 const status=form.querySelector('p')!,list=form.querySelector<HTMLElement>('.rows')!
 const error=(e:unknown)=>status.textContent=t(String(e))
 try{
 const state=await invoke<State>('preferences',{action:'list'})
 let rows=state.apps
 lang.value=state.lang;start.checked=state.start;start.disabled=add.disabled=state.sandbox
 panel.addEventListener('locale',()=>{lang.value=document.documentElement.lang;void change(false)})
 lang.onchange=()=>void change(true)
 async function change(persist:boolean){
 try{if(persist)await invoke('preferences',{action:'language',lang:lang.value})
 setLanguage(lang.value)
 const draft=rows,checked=start.checked
 panel.replaceChildren()
 const host=panel.parentElement!
 panel.remove()
 await settings(host,{rows:draft,checked})
 }catch(e){error(e)}
 }
 function draw(){
 list.replaceChildren()
 if(!rows.length)list.textContent=t('暂无软件')
 rows.forEach((row,i)=>{
 const line=document.createElement('div'),name=document.createElement('input'),path=document.createElement('small')
 name.value=row[0];name.setAttribute('aria-label',t('显示名称'));name.oninput=()=>row[0]=name.value
 path.textContent=path.title=row[1];line.append(name,path)
 for(const [delta,label] of [[-1,'↑'],[1,'↓'],[0,t('删除')]] as const){
 const b=document.createElement('button');b.textContent=label;b.disabled=i+delta<0||i+delta>=rows.length
 b.title=delta?t(delta<0?'上移':'下移'):label
 b.onclick=()=>{rows.splice(i,1);if(delta)rows.splice(i+delta,0,row);draw()}
 line.append(b)
 }
 list.append(line)
 })
 }
 add.onclick=async()=>{try{
 const path=await invoke<string|null>('pick_exe')
 if(path){rows.push([path.split(/[\\/]/).pop()!.replace(/\.exe$/i,''),path]);draw();list.querySelector<HTMLInputElement>('div:last-child input')?.select()}
 }catch(e){error(e)}}
 reset.onclick=async()=>{try{rows=await invoke<Row[]>('preferences',{action:'defaults'});draw()}catch(e){error(e)}}
 save.onclick=async()=>{
 save.disabled=true
 try{
 const result=await invoke<State>('preferences',{action:'save',apps:rows.map(([n,p])=>[n.trim(),p]),start:start.checked===state.start?null:start.checked})
 state.start=result.start;rows=result.apps;draw();await refreshTargets();status.textContent=t('已更新')
 }catch(e){error(e)}finally{save.disabled=false}
 }
 if(draft){rows=draft.rows;start.checked=draft.checked}
 draw()
 }catch(e){error(e)}
}
