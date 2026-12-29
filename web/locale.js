const english=new URLSearchParams(location.search).get('lang')==='en'
const labels=LANGUAGE_DATA
const translate=key=>english?(labels[key]??key):key
if(english){
 document.documentElement.lang='en'
 const language=document.getElementById('language')
 language.href='?lang=ko'
 language.textContent='KO ↗'
 // Translate only the initial controls, never user-authored content.
 for(const el of document.body.querySelectorAll(':not(script)')){
  for(const attr of ['title','aria-label','placeholder']){
   if(el.hasAttribute(attr))el.setAttribute(attr,translate(el.getAttribute(attr)))
  }
  for(const node of el.childNodes){
   if(node.nodeType!==Node.TEXT_NODE)continue
   const key=node.data.trim()
   if(labels[key])node.data=node.data.replace(key,translate(key))
  }
 }
}
