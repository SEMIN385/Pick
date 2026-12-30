import {readFileSync,writeFileSync} from 'node:fs'
const path=s=>new URL(s,import.meta.url)
const t=JSON.parse(readFileSync(path('design-tokens.json'),'utf8').replace(/^\uFEFF/,''))
if(!t.opaque||t.allowBlur) throw Error('Opaque surfaces only')
const entries=Object.entries
const css=(items,suffix='')=>entries(items).map(([k,v])=>'--'+k+':'+v+suffix+';').join('')
const src='body{'+css(t.metrics,'px')+css(t.mist)+'font-family:"'+t.font+'",sans-serif;font-size:var(--body)}body.dark{'+css(t.graphite)+'}'
const rust=entries(t.metrics).map(([k,v])=>'pub const '+k.toUpperCase()+':f32='+v+'.;').join('\n')+'\npub const FONT:&str="'+t.font+'";\n'+entries(t.mist).map(([k,v])=>'pub const '+k.toUpperCase()+':[u32;2]=[0x'+v.slice(1)+',0x'+t.graphite[k].slice(1)+'];').join('\n')
if(process.argv[2])writeFileSync(process.argv[2],rust)
else writeFileSync(path('apps/peek-viewer/src/tokens.css'),src+'\n')
