// Tab memory only: survives document and frame switches, never saved.
let copiedStyle
const styleKeys=['gradient','blend','opacity','shadow','blur','radius','glass','border','innerShadow']
const canCopyStyle=()=>selection.size===1&&!!pick()&&!pick().hidden&&!pick().image
function canPasteStyle(){
 if(!copiedStyle||!selection.size)return false
 const link=doc.layers[selection.values().next().value]?.link
 if(link){
  if(shared||!['component','style'].includes(link[0]))return false
  return doc.layers.every((l,i)=>{
   const peer=l.link?.[0]===link[0]&&l.link[1]===link[1]
   return peer===selection.has(i)&&(!peer||!l.hidden)
  })
 }
 for(const i of selection){
  const l=doc.layers[i]
  if(l.hidden||l.link||l.image)return false
 }
 return true
}
function syncStyle(){
 $('styleRow').hidden=!selection.size
 $('copyStyle').disabled=!canCopyStyle()
 $('pasteStyle').disabled=!canPasteStyle()
}
function copyStyle(){
 if(!canCopyStyle())return
 const {color,stroke=0,style}=pick()
 const picked=styleKeys.filter(key=>style?.[key]!=null).map(key=>[key,style[key]])
 copiedStyle={color,stroke,style:structuredClone(Object.fromEntries(picked))}
 syncStyle()
 notice('스타일을 복사했습니다.')
}
function pasteStyle(){
 if(!copiedStyle||!selection.size)return
 const i=selection.values().next().value,l=doc.layers[i]
 if(l.link&&canPasteStyle()){
  const style={...l.style}
  for(const key of styleKeys)delete style[key]
  return apply({set:[i,{...l,...copiedStyle,style:{...style,...copiedStyle.style}}]})
 }
 if(!canPasteStyle()||!apply({appearance:{to:[...selection],...copiedStyle}}))
  notice('스타일이 이미 같거나 대상에 적용할 수 없습니다.')
}
$('copyStyle').onclick=copyStyle
$('pasteStyle').onclick=pasteStyle
function syncReuse(l,box){
 syncStyle()
 $('flow').hidden=!!box
 $('axis').value=doc.layout?.axis||''
 $('nested').hidden=!doc.layout
 $('inner').value=doc.layout?.inner||'column'
 $('innerAlign').value=doc.layout?.innerAlign||'start'
 $('justify').value=doc.layout?.justify||'start'
 $('justify').disabled=!!(doc.layout?.spread||doc.layout?.hug)
 for(const key of ['innerGap','lineGap']){
  $(key).value=doc.layout?.[key]??''
  $(key).placeholder=String(doc.layout?.gap??16)
 }
 $('lineGap').disabled=!doc.layout?.wrap
 $('cross').value=doc.layout?.align||'start'
 $('spread').checked=!!doc.layout?.spread
 $('flowWrap').checked=!!doc.layout?.wrap
 $('flowWrap').disabled=!!doc.layout?.hug
 $('hug').disabled=!!doc.layout?.wrap
 $('spread').disabled=$('cross').disabled=!!doc.layout?.hug
 $('hug').checked=!!doc.layout?.hug
 $('fitSize').hidden=$('spacing').hidden=!doc.layout
 for(const key of ['gap','padding'])$(key).value=doc.layout?.[key]??16
 $('prototype').hidden=!l
 $('jump').value=l?.jump||''
 $('links').hidden=!l||!!l.image
 if(!l||l.image)return
 $('linkMode').value=l.link?.[0]||'component'
 syncColorSource()
 $('linkName').value=l.link?.[1]||''
 $('detach').disabled=!l.link
 syncVariants(l.link)
}
$('linkName').onfocus=linkOptions
function linkOptions(){
 const mode=$('linkMode').value,names=new Set(doc.layers.filter(l=>l.link?.[0]===mode).map(l=>l.link[1]))
 $('existing').replaceChildren(...Array.from(names,name=>new Option(name,name)))
}
$('linkMode').onchange=()=>{$('linkName').value='';syncColorSource();linkOptions()}
$('connect').onclick=()=>{
 const name=$('linkName').value.trim()
 if(!name)return notice('연결할 이름을 입력하세요.')
 patch({link:[$('linkMode').value,name]})
}
$('detach').onclick=()=>patch({link:null})
for(const id of ['axis','gap','padding','hug','inner','cross','spread','flowWrap','innerGap','innerAlign','justify','lineGap'])$(id).onchange=()=>{
 const axis=$('axis').value
 const layout={axis,wrap:$('flowWrap').checked,inner:$('inner').value,align:$('cross').value,
  spread:$('spread').checked,hug:$('hug').checked,gap:$('gap').valueAsNumber,padding:$('padding').valueAsNumber}
 for(const key of ['innerAlign','justify'])if($(key).value!=='start')layout[key]=$(key).value
 for(const key of ['innerGap','lineGap'])if($(key).value!=='')layout[key]=$(key).valueAsNumber
 if(!apply({layout:axis?layout:null},-1))
  notice('간격·여백과 프레임 크기(최대 4096px)를 확인하세요.')
}

$('jump').onchange=e=>patch({jump:e.target.value})

// Variant families use the same "Name / State" convention as library entries.
function syncVariants(link){
 $('variantRow').hidden=true
 const [mode,name='']=link||[],at=name.lastIndexOf(' / ')
 if(at<1)return
 const prefix=name.slice(0,at+3),names=new Set([name])
 const sibling=n=>n.startsWith(prefix)&&n.lastIndexOf(' / ')===at
 for(const entry of library)if(mode===entry.mode&&sibling(entry.name))names.add(entry.name)
 for(const {link} of doc.layers){
  if(link?.[0]===mode&&sibling(link[1]))names.add(link[1])
  // Keep the dropdown bounded. Additional names remain available through Link.
  if(names.size>=256)break
 }
 if(names.size<2)return
 const menu=$('switchVariant')
 menu.replaceChildren(...Array.from(names,n=>new Option(n.slice(prefix.length),n)))
 menu.value=name
 $('variantRow').hidden=false
}
$('switchVariant').onchange=()=>{
 const link=pick()?.link
 if(!link||$('variantRow').hidden)return
 const name=$('switchVariant').value
 const entry=library.find(e=>e.mode===link[0]&&e.name===name)
 if(entry)useEntry(entry)
 else patch({link:[link[0],name]})
}
