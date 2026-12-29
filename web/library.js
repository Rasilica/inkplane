let library=[]
function loadLibrary(text,index=0){
 const entries=JSON.parse(text),names=new Set()
 if(!Array.isArray(entries)||!entries.length||entries.length>128)throw Error()
 for(const {mode,name,value} of entries){
  const key=mode+':'+name
  if(typeof name!=='string'||!name.trim()||/[\x00-\x1f\x7f]/.test(name)||
     new TextEncoder().encode(name).length>80||names.has(key))throw Error()
  names.add(key)
  if(mode==='color'&&typeof value==='string'&&/^#[a-f0-9]{6}$/i.test(value))continue
  if(mode!=='component')throw Error()
  const bytes=new TextEncoder().encode(JSON.stringify(value))
  const ptr=wasm.buffer(bytes.length)
  if(!ptr)throw Error()
  new Uint8Array(wasm.memory.buffer,ptr,bytes.length).set(bytes)
  if(!wasm.valid_asset())throw Error()
 }
 library=entries
 $('assetList').replaceChildren(...entries.map(({mode,name})=>new Option((mode==='color'?'● ':'◇ ')+name)))
 $('assetList').selectedIndex=index
 $('useEntry').disabled=$('saveLibrary').disabled=false
}
$('capture').onclick=()=>{
 const l=pick(),mode=$('linkMode').value
 if(!l||l.image||mode==='style')return notice('컴포넌트 또는 색상 토큰을 선택하세요.')
 const variant=$('variant').value.trim(),base=$('linkName').value.trim()
 const name=base&&mode==='component'&&variant?base+' / '+variant:base
 const value=mode==='color'?l.color:{...l,group:undefined,link:undefined,x:0,y:0,hidden:false}
 const next=library.filter(e=>e.mode!==mode||e.name!==name)
 try{loadLibrary(JSON.stringify([...next,{mode,name,value}]),next.length)}
 catch{notice('이름과 라이브러리 크기를 확인하세요.')}
}
$('useEntry').onclick=()=>{
 const entry=library[$('assetList').selectedIndex],l=pick()
 if(!entry||!l||l.image)return
 const {mode,name,value}=entry
 const next=mode==='color'?{...l,color:value}:{...value,x:l.x,y:l.y,hidden:l.hidden}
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
