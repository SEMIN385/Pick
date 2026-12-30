import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync,readdirSync} from 'node:fs'
const read=p=>readFileSync(p,'utf8')
test('zh-CN and en-US labels cover the viewer and renderer',()=>{
 const en=JSON.parse(read('src/strings.json'))
 const files=['index.html']
 for(const dir of ['src','studio','src-tauri/src','../../crates/peek-core/src'])
 for(const file of readdirSync(dir))if(/\.(ts|js|rs)$/.test(file)&&file!=='i18n.ts')files.push(dir+'/'+file)
 for(const f of files)for(const word of read(f).match(/[一-龥]+/g)??[]){
 assert.ok(en[word]?.trim()&&(word==='简体中文'||!/[一-龥]/.test(en[word])),f+' '+word)
 }
})
