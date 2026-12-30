self.onmessage=async({data:{wasm,model,format}})=>{
 try{
 const lib=await occtimportjs({wasmBinary:wasm})
 postMessage(45)
 const result=lib.ReadFile(format,new Uint8Array(model),null)
 if(!result.success||!result.meshes.length)throw Error("CAD 离散化失败")
 const parts=[],blocks=[]
 for(const m of result.meshes){
 const pos=new Float32Array(m.attributes.position.array),normal=new Float32Array(m.attributes.normal?.array||[]),index=new Uint32Array(m.index.array)
 parts.push({name:m.name,color:m.color,faces:m.brep_faces,p:pos.length,n:normal.length,i:index.length})
 blocks.push(pos,normal,index)
 }
 const json=new TextEncoder().encode(JSON.stringify(parts))
 const offset=8+Math.ceil(json.length/4)*4
 const bytes=new Uint8Array(offset+blocks.reduce((n,b)=>n+b.byteLength,0))
 bytes.set([80,75,77,49]);new DataView(bytes.buffer).setUint32(4,json.length,true);bytes.set(json,8)
 let p=offset;for(const b of blocks){bytes.set(new Uint8Array(b.buffer),p);p+=b.byteLength}
 postMessage(bytes.buffer,[bytes.buffer])
 }catch(e){postMessage(String(e))}
}
