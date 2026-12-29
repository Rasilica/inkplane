function syncReuse(l,box){
 $('flow').hidden=!!box
 $('axis').value=doc.layout?.axis||''
 $('nested').hidden=!doc.layout
 $('inner').value=doc.layout?.inner||'column'
 $('cross').value=doc.layout?.align||'start'
 $('spread').checked=!!doc.layout?.spread
 $('spread').disabled=$('cross').disabled=!!doc.layout?.hug
 $('hug').checked=!!doc.layout?.hug
 $('fitSize').hidden=$('spacing').hidden=!doc.layout
 for(const key of ['gap','padding'])$(key).value=doc.layout?.[key]??16
 $('prototype').hidden=!l
 $('jump').value=l?.jump||''
 $('links').hidden=!l||!!l.image
 if(!l||l.image)return
 $('linkMode').value=l.link?.[0]||'component'
 $('linkName').value=l.link?.[1]||''
 $('detach').disabled=!l.link
}
$('linkName').onfocus=linkOptions
function linkOptions(){
 const mode=$('linkMode').value,names=new Set(doc.layers.filter(l=>l.link?.[0]===mode).map(l=>l.link[1]))
 $('existing').replaceChildren(...Array.from(names,name=>new Option(name,name)))
}
$('linkMode').onchange=()=>{$('linkName').value='';linkOptions()}
$('connect').onclick=()=>{
 const name=$('linkName').value.trim()
 if(!name)return notice('연결할 이름을 입력하세요.')
 patch({link:[$('linkMode').value,name]})
}
$('detach').onclick=()=>patch({link:null})
for(const id of ['axis','gap','padding','hug','inner','cross','spread'])$(id).onchange=()=>{
 const axis=$('axis').value
 if(!apply({layout:axis?{axis,inner:$('inner').value,align:$('cross').value,spread:$('spread').checked,hug:$('hug').checked,gap:$('gap').valueAsNumber,padding:$('padding').valueAsNumber}:null},-1))
  notice('간격·여백과 프레임 크기(최대 4096px)를 확인하세요.')
}

$('jump').onchange=e=>patch({jump:e.target.value})
