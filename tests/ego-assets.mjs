if(!(await p.url()).includes('/inkplane/target/'))throw Error('local only')
console.log(await p.evaluate(()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const before=JSON.stringify(doc)
 const a={kind:'rect',x:0,y:0,w:30,h:30,color:'#111111'}
 check(!apply({append:[a,{...a,w:0}]})&&JSON.stringify(doc)===before,'atomic')
 check(apply({append:[a,{...a,x:40}]}),'append')
 check(doc.layers.at(-1).group&&doc.layers.at(-1).group===doc.layers.at(-2).group,'group')
 apply('undo');check(JSON.stringify(doc)===before,'undo')
 apply('redo');check(doc.layers.length===JSON.parse(before).layers.length+2,'redo');apply('undo')
 return 'append ok'
}))
console.log(await p.evaluate(async()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const counts={},bad=[],overflow=[]
 check($("assetTheme").options.length===29,"style count")
 const gc=document.createElement('canvas').getContext('2d')
 for(let theme=0;theme<29;theme++){
  const {entries,bg}=assetShelf.catalog(theme)
  const ui=entries.filter(a=>a.kind==='ui')
  check(new Set(ui.map(a=>a.name)).size===200,'200 distinct names')
  check(new Set(ui.map(a=>JSON.stringify(a.make().map(({text,color,...l})=>l)))).size===200,'geometry')
  for(const a of entries){
   if(!theme)counts[a.kind]=(counts[a.kind]||0)+1
   if(theme&&a.kind==='icon')continue
   const layers=a.make()
   for(const l of layers){
    const bytes=new TextEncoder().encode(JSON.stringify(l)),ptr=wasm.buffer(bytes.length)
    new Uint8Array(wasm.memory.buffer,ptr,bytes.length).set(bytes)
    if(!wasm.valid_asset())bad.push([a.name,l])
    if(l.kind==='text'&&!theme){
     gc.font=(l.bold?'bold ':'')+l.style.fontSize+'px system-ui'
     if(gc.measureText(l.text).width>l.w+1)overflow.push([a.name,l.text,l.w,Math.ceil(gc.measureText(l.text).width)])
    }
   }
   if(a.kind!=='icon'){
    const canvas=templateThumbnail(()=>({width:360,height:260,background:bg,layers}))
    await canvas.paint()
    canvas.width=canvas.height=0
   }
  }
 }
 check(!overflow.length,JSON.stringify(overflow.slice(0,3)))
 check(!bad.length,JSON.stringify(bad.slice(0,2)))
 $('assetOpen').click()
 const search=q=>{$('assetSearch').value=q;$('assetSearch').dispatchEvent(new Event('input'));return $('assetGrid').firstChild?.title}
 check(search('검색')===search('search')&&search('검색')==='search','search')
 $('assetGrid').firstChild.click()
 check(doc.layers.at(-1).kind==='path'&&selection.size===2,'path')
 undo()
 await new Promise(r=>setTimeout(r,40))
 $('assetOpen').click()
 search('Weekly Bar Chart')
 $('assetGrid').firstChild.click()
 check(doc.layers.at(-1).name==='Weekly Bar Chart','bar')
 undo()
 return {counts,overflow}
}))
console.log(await p.evaluate(async()=>{
 const layer={kind:'rect',x:1,y:1,w:32,h:24,color:'#333333'}
 apply({append:[layer]},doc.layers.length)
 $('assetOpen').click()
 $('assetApply').checked=true
 $('assetSearch').value='color accent'
 $('assetSearch').dispatchEvent(new Event('input'))
 $('assetGrid').firstChild.click()
 if(pick()?.color.toLowerCase()!=='#4945cf'||pick().w!==32)throw Error('token')
 undo()
 if(doc.layers.at(-1).color.toLowerCase()!=='#333333')throw Error('token undo')
 undo()
 return 'token ok'
}))
console.log(await p.evaluate(()=>{
 const a={kind:'rect',x:0,y:0,w:40,h:30,color:'#123456'}
 if(!apply({open:{version:1,width:500,height:300,background:'#ffffff',layers:[a]}}))throw Error('fixture')
 if(!apply({layout:{axis:'row',inner:'column',gap:10,padding:8}},0))throw Error('layout')
 if(apply({append:[a,a]}))throw Error('layout distorts grouped assets')
 $('assetOpen').click()
 $('assetApply').click()
 $('assetSearch').value='space 24'
 $('assetSearch').dispatchEvent(new Event('input'))
 $('assetGrid').firstChild.click()
 if(doc.layout.gap!==24||doc.layers[0].w!==40)throw Error('spacing')
 return 'spacing ok'
}))
