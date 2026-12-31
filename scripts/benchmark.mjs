import fs from 'node:fs'
import net from 'node:net'
import path from 'node:path'
import {spawn,execFileSync} from 'node:child_process'
import {once} from 'node:events'
import {randomUUID} from 'node:crypto'
import {setTimeout as wait} from 'node:timers/promises'
import assert from 'node:assert/strict'
const sid=execFileSync('whoami',['/user','/fo','csv','/nh'],{encoding:'utf8'}).match(/S-1-[\d-]+/)[0]
const files=['photo.jpg','rgb.psd','vector.pdf','photo.webp','sample.nef','sky.hdr','light.exr','big.png']
const rows=['phase,file,bytes,trial,ms,output_sha256']
for(let run=0;run<21;run++){
 const tag='bench'+randomUUID(),cwd=path.resolve('sandbox',tag)
 fs.mkdirSync(cwd,{recursive:true})
 const pipe='\\\\.\\pipe\\QuickLook.App.Pipe.'+sid+'.'+tag
 const log='events-'+tag+'.ndjson'
 const p=spawn(path.resolve(process.argv[2],'peek-daemon.exe'),['--sandbox-pipe',tag,'--headless'],{cwd,windowsHide:true,env:{...process.env,PEEK_SANDBOX:cwd}})
 const done=once(p,'exit')
 await wait(300)
 const socket=net.connect(pipe)
 await once(socket,'connect')
 const watcher=fs.watch(cwd)
 let pending,offset=0
 watcher.on('change',(_,name)=>{
  if(!pending||name!==log)return
  const stamp=performance.now()
  const lines=fs.readFileSync(path.join(cwd,log),'utf8')
  let end
  while((end=lines.indexOf('\n',offset))>=0){
   const msg=JSON.parse(lines.slice(offset,end));offset=end+1
   if(msg.Presented){pending([stamp,msg.Presented]);pending=null;break}
  }
 })
 async function measure(file,phase,i){
  const sample=path.resolve('tests/data',file)
  let timer
  const ready=new Promise((resolve,reject)=>{pending=resolve;timer=setTimeout(()=>reject(Error(file)),15000)})
  const start=performance.now()
  socket.write('QuickLook.App.PipeMessages.Switch|'+sample+'\n')
  const [stop,[id,result]]=await ready
  clearTimeout(timer)
  const [actual,hash]=result.split('|')
  assert.equal(actual,sample);assert.match(hash,/^[a-f0-9]{64}$/)
  if(phase)rows.push([phase,file,fs.statSync(sample).size,i,(stop-start).toFixed(3),hash].join(','))
 }
 try{
  if(run<20)await measure(files[0],'first',run+1)
  else for(let i=0;i<=30;i++)for(const f of files)await measure(f,i?'warm':'',i)
 }finally{
  watcher.close();socket.end('#exit\n');assert.equal((await done)[0],0)
 }
}
fs.writeFileSync('docs/benchmark-3.1.0.csv',rows.join('\n')+'\n')
