const FIND_PAGE=8
let findPage,findAt=0

function openLayerFind(){
 $('findQuery').value=''
 searchLayers()
 $('findDialog').showModal()
 $('findQuery').focus()
}

function searchLayers(){
 showFound(doc.layers.length,null)
}

function showFound(before,previous){
 const bytes=new TextEncoder().encode($('findQuery').value)
 // wasm.buffer may grow memory, so read memory.buffer only after the call.
 const input=wasm.buffer(bytes.length)
 new Uint8Array(wasm.memory.buffer,input,bytes.length).set(bytes)
 const count=Math.max(0,wasm.find_layers(before,bytes.length))
 const output=wasm.buffer(0)
 const view=new DataView(wasm.memory.buffer,output,count*4)
 const shown=Array.from({length:Math.min(count,FIND_PAGE)},(_,n)=>view.getUint32(n*4,true))
 const start=previous?previous.start+FIND_PAGE:0
 // Store a cursor per visited page, never a copy of the matching layers.
 findPage={before,previous,start,next:count>FIND_PAGE?shown.at(-1):null}
 $('findItems').replaceChildren(...shown.map(foundOption))
 $('findState').textContent=shown.length?(start+1)+'–'+(start+shown.length):'검색 결과 없음'
 $('findPrev').disabled=!previous
 $('findNext').disabled=findPage.next===null
 markFound(0)
}

function foundOption(i){
 const l=doc.layers[i],el=document.createElement('div')
 const span=document.createElement('span'),small=document.createElement('small')
 el.id='findItem'+i
 el.setAttribute('role','option')
 el.dataset.index=i
 span.textContent=l.name||autoName(l,i)
 small.textContent=names[l.kind]+' · '+(i+1)
 el.append(span,small)
 icon(el,l.image?'sample':l.kind)
 // Set after icon(), which would otherwise copy the title into aria-label.
 el.title=l.kind==='text'?span.textContent+'\n'+l.text:span.textContent
 el.onclick=()=>goToLayer(i)
 return el
}

function markFound(at){
 const options=[...$('findItems').children]
 findAt=Math.max(0,Math.min(options.length-1,at))
 options.forEach((el,n)=>el.setAttribute('aria-selected',n===findAt))
 const current=options[findAt]
 if(!current)return $('findQuery').removeAttribute('aria-activedescendant')
 $('findQuery').setAttribute('aria-activedescendant',current.id)
 current.scrollIntoView({block:'nearest'})
}

function goToLayer(i){
 if(!$('findDialog').open)return
 $('findDialog').close()
 setTool('select',false)
 const l=doc.layers[i],cx=(l.x+l.w/2)*zoom,cy=(l.y+l.h/2)*zoom
 if(ox+cx<0||oy+cy<0||ox+cx>=canvas.clientWidth||oy+cy>=canvas.clientHeight){
  autoFit=false
  ox=canvas.clientWidth/2-cx
  oy=canvas.clientHeight/2-cy
 }
 choose([i])
 canvas.focus()
}

$('findQuery').oninput=searchLayers
$('findNext').onclick=()=>{
 showFound(findPage.next,findPage)
 $('findQuery').focus()
}
$('findPrev').onclick=()=>{
 const page=findPage.previous
 showFound(page.before,page.previous)
 $('findQuery').focus()
}
$('findQuery').onkeydown=e=>{
 if(e.isComposing||e.keyCode===229)return
 if(!['ArrowUp','ArrowDown','Enter','Escape'].includes(e.key))return
 // A search input would spend Escape on clearing its text instead of closing the dialog.
 e.preventDefault()
 e.stopPropagation()
 if(e.key==='Escape')return $('findDialog').close()
 if(e.key!=='Enter')return markFound(findAt+(e.key==='ArrowDown'?1:-1))
 const current=$('findItems').children[findAt]
 if(current)goToLayer(Number(current.dataset.index))
}
