import strings from './strings.json'
const dictionary:Record<string,string>=strings
export function t(text:string){
 return document.documentElement.lang==='en-US'?text.replace(/[一-龥]+|，|。/g,k=>dictionary[k]??({'，':', ','。':'. '} as Record<string,string>)[k]??k):text
}
const updates:Array<()=>void>=[]
export function registerLabels(){
 for(const node of document.querySelectorAll('header *,footer *,#message')){
  for(const attr of ['title','aria-label']){
   const value=node.getAttribute(attr)
   if(value&&/[一-龥]/.test(value))updates.push(()=>node.setAttribute(attr,t(value)))
  }
  for(const child of node.childNodes){
   const value=child.textContent
   if(child.nodeType===Node.TEXT_NODE&&value&&/[一-龥]/.test(value))updates.push(()=>child.textContent=t(value))
  }
 }
}
export function setLanguage(lang:string){
 document.documentElement.lang=lang
 updates.forEach(update=>update())
 if(document.querySelector('.preferences'))document.querySelector('#name')!.textContent=t('Pick · 设置')
}
