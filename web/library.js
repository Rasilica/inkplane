let library=[],resolvedColors=new Map()
function resolveColors(entries){
 const colors=new Map(entries.filter(e=>e.mode==='color').map(e=>[e.name,e.value]))
 const resolving=new Set()
 function resolve(name){
  const value=colors.get(name)
  if(typeof value==='string'&&/^#[a-f0-9]{6}$/i.test(value))return value
  if(!value||typeof value.ref!=='string'||Object.keys(value).length!==1||resolving.has(name))throw Error()
  resolving.add(name)
  const hex=resolve(value.ref)
  resolving.delete(name)
  colors.set(name,hex)
  return hex
 }
 for(const name of colors.keys())resolve(name)
 return colors
}
function syncColorSource(){
 $('colorSourceRow').hidden=$('linkMode').value!=='color'||!resolvedColors.size
 $('colorSource').value=''
}
function loadLibrary(text,index=0){
 const entries=JSON.parse(text),names=new Set()
 if(!Array.isArray(entries)||!entries.length||entries.length>128)throw Error()
 for(const {mode,name,value} of entries){
  const key=mode+':'+name
  if(typeof name!=='string'||!name.trim()||/[\x00-\x1f\x7f]/.test(name)||
     new TextEncoder().encode(name).length>80||names.has(key))throw Error()
  names.add(key)
  if(mode==='color')continue
  if(mode!=='component')throw Error()
  const bytes=new TextEncoder().encode(JSON.stringify(value))
  const ptr=wasm.buffer(bytes.length)
  if(!ptr)throw Error()
  new Uint8Array(wasm.memory.buffer,ptr,bytes.length).set(bytes)
  if(!wasm.valid_asset())throw Error()
 }
 resolvedColors=resolveColors(entries)
 $('colorSource').replaceChildren(new Option('현재 색상',''),...Array.from(resolvedColors.keys(),n=>new Option(n,n)))
 syncColorSource()
 const modes=new Set()
 for(const {name} of entries){
  const at=name.lastIndexOf(' / ')
  if(at>0&&name.slice(at+3).trim())modes.add(name.slice(at+3))
 }
 $('themeMode').replaceChildren(...Array.from(modes,name=>new Option(name,name)))
 $('themeRow').hidden=!modes.size
 library=entries
 $('assetList').replaceChildren(...entries.map(({mode,name})=>new Option((mode==='color'?'● ':'◇ ')+name)))
 $('assetList').selectedIndex=index
 $('useEntry').disabled=$('saveLibrary').disabled=false
 syncVariants(pick()?.link)
}
$('capture').onclick=()=>{
 const l=pick(),mode=$('linkMode').value
 if(!l||l.image||mode==='style')return notice('컴포넌트 또는 색상 토큰을 선택하세요.')
 const variant=$('variant').value.trim(),base=$('linkName').value.trim()
 const name=base&&variant?base+' / '+variant:base
 const ref=$('colorSource').value
 const value=mode==='color'?(ref?{ref}:l.color):{...l,group:undefined,link:undefined,x:0,y:0,hidden:false}
 const next=library.filter(e=>e.mode!==mode||e.name!==name)
 try{loadLibrary(JSON.stringify([...next,{mode,name,value}]),next.length)}
 catch{notice('이름과 라이브러리 크기를 확인하세요.')}
}
$('useEntry').onclick=()=>useEntry(library[$('assetList').selectedIndex])
function useEntry(entry){
 const l=pick()
 if(!entry||!l||l.image)return
 const {mode,name,value}=entry
 const next=mode==='color'?{...l,color:resolvedColors.get(name)}:{...value,x:l.x,y:l.y,hidden:l.hidden,group:l.group,name:l.name}
 apply({set:[single(),{...next,link:[mode,name]}]})
}
$('saveLibrary').onclick=()=>download(new Blob([JSON.stringify(library)]),'.library.json')
$('readLibrary').onchange=async e=>{
 const file=e.target.files[0]
 e.target.value=''
 if(!file)return
 try{
  if(file.size>2000000)throw Error()
  const text=await file.text()
  if(!library.length||confirm('현재 라이브러리 목록을 교체할까요?'))loadLibrary(text)
 }catch{notice('이름과 라이브러리 크기를 확인하세요.')}
}

// Keep the links stable. "Surface / Night" supplies the value for "Surface".
$('applyTheme').onclick=()=>{
 const suffix=' / '+$('themeMode').value
 const theme=library.filter(e=>e.name.endsWith(suffix)).map(({mode,name,value})=>({
  mode,name:name.slice(0,-suffix.length),value:mode==='color'?resolvedColors.get(name):value
 }))
 const names=new Set(theme.map(e=>e.mode+':'+e.name))
 if(!doc.layers.some(l=>l.link&&names.has(l.link.join(':'))))return notice('연결된 항목이 없습니다.')
 apply({theme:theme.map(({mode,name,value})=>({[mode]:[name,value]}))})
}
