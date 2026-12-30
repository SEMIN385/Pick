import {readFileSync as read} from 'node:fs'
import assert from 'node:assert/strict'
const ico=read('apps/peek-viewer/src-tauri/icons/icon.ico')
const sizes=[16,20,24,28,32,36,40,48,60,64,72,80,96,128,256]
assert.equal(ico.readUInt16LE(4),sizes.length)
for(const app of ['Pick','QuickLook','peek-daemon','peek-fast2d','peek-viewer']){
 const file=read(process.argv[2]+'/'+app+'.exe')
 for(const [i,n] of sizes.entries()){
 const p=6+16*i,len=ico.readUInt32LE(p+8),offset=ico.readUInt32LE(p+12)
 const img=ico.subarray(offset,offset+len)
 assert.equal(img.readUInt32BE(16),n)
 assert.equal(img.readUInt32BE(20),n)
 assert.ok(file.includes(img),app+' icon '+n)
 }
 console.log(app,sizes.length)
}
