import {execFileSync} from 'node:child_process'
import {readFileSync,lstatSync} from 'node:fs'
import {createRequire} from 'node:module'
const {parse}=createRequire(new URL('../apps/peek-viewer/package.json',import.meta.url))('yaml')
const files=new Set(execFileSync('git',['ls-files','--cached','--others','--exclude-standard','-z'],{encoding:'utf8'}).split('\0').filter(Boolean))
const issues=[]
for(const f of ['LICENSE','THIRD_PARTY_LICENSES.md','SECURITY.md','CONTRIBUTING.md','README.md','README_CN.md','.github/workflows/ci.yml','.github/workflows/release.yml']){
 if(!files.has(f))issues.push('missing '+f)
}
const terms=['阿漂'+'的车库','garage'+'-test','绘'+'形','绘'+'影','AI'+'项目']
let yaml=0
for(const file of files){
 const stat=lstatSync(file)
 if(!stat.isFile()||/(^|\/)(sandbox|dist|cache|target|node_modules)\/|(^|\/)(send_to|language)\.json$/i.test(file))issues.push('private '+file)
 if(stat.size>1048576&&/\.(exe|dll|wasm|zip)$/i.test(file))issues.push('large '+file)
 const bytes=readFileSync(file)
 const text=file+'\n'+bytes.toString('utf8')+'\n'+bytes.toString('utf16le')
 if(/\/src\/.*\.(rs|ts|js)$/i.test(file)&&/\b[0-9a-f]{64}\b/i.test(text))issues.push('review embedded digest '+file)
 if(terms.some(t=>text.toLowerCase().includes(t.toLowerCase()))||/\b[a-z]:[\\/](?!\/)[\w\u4e00-\u9fff .-]{2,}|\/(?:Users|home)\/[^/\s]+\/(?:Desktop|Documents|Downloads)\//i.test(text))issues.push('privacy '+file)
 if(/\.ya?ml$/i.test(file)){
 const data=parse(bytes.toString('utf8'))
 if(!data||file.startsWith('.github/workflows/')&&(!data.jobs||!data.on))issues.push('invalid '+file)
 yaml++
 }
}
console.log({files:files.size,yaml,issues})
if(issues.length)process.exitCode=1

