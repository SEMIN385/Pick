import {build} from 'vite'
import {copyFileSync,readFileSync,writeFileSync,readdirSync} from 'node:fs'
import {createHash} from 'node:crypto'
const out=process.env.PICK_RUNTIME+'/'
if(!process.env.PICK_RUNTIME)throw Error('Run scripts/fetch-runtime.ps1')
await build({build:{lib:{entry:'studio/scene.js',formats:['es'],fileName:()=>'scene.js'},minify:'esbuild',outDir:out,emptyOutDir:false,rollupOptions:{output:{inlineDynamicImports:true}}}})
for(const f of ['occt-import-js.js','occt-import-js.wasm','license.occt-import-js.txt','license.occt.txt'])copyFileSync('node_modules/occt-import-js/dist/'+f,out+f)
copyFileSync('node_modules/three/LICENSE',out+'license.three.txt')
writeFileSync(out+'cad-worker.js',readFileSync('studio/cad-worker.js','utf8').replaceAll('\r\n','\n'))
// Modified Emscripten glue, LGPL-2.1
const glue=out+'occt-import-js.js'
const src=readFileSync(glue,'utf8')
const patched=src.replace('newFunc(Function,args)(...closureArgs)',`function(...values){
 const stack=[],args=argTypes.slice(2).map((t,i)=>t.toWireType(stack,values[i]))
 if(isClassMethodFunc)args.unshift(argTypes[1].toWireType(stack,this))
 try{const r=cppInvokerFunc(cppTargetFunc,...args);if(returns)return argTypes[0].fromWireType(r)}
 finally{runDestructors(stack)}
}`).replace('newFunc(Function,params)(...args)',`function(obj,func,destructorsRef,ptr){
 const values=types.map(t=>{const x=t.readValueFromPointer(ptr);ptr+=t.argPackAdvance;return x})
 const result=kind===1?Reflect.construct(func,values):func.apply(obj,values)
 if(!retType.isVoid)return emval_returnValue(retType,destructorsRef,result)
}`)
if(patched.includes('newFunc(Function,'))throw Error('Unsupported OCCT version')
writeFileSync(glue,'// Pick modification: closure-based embind adapters for CSP, LGPL-2.1\n'+patched)
