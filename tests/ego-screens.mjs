if(!(await p.url()).includes("/inkplane/target/"))throw Error("local QA only")
console.log(await p.evaluate(()=>{
 const assert=(ok,m)=>{if(!ok)throw Error(m)}
 const before=JSON.stringify(doc)
 for(let theme=0;theme<29;theme++){
  const screens=assetShelf.catalog(theme).entries.filter(a=>a.kind==="screen")
  assert(screens.length===100&&new Set(screens.map(a=>a.name)).size===100,'screen catalog')
  assert(new Set(screens.map(a=>a.ko)).size===100,'localized titles')
  for(const a of screens){
   const append=a.make()
   assert(append.filter(l=>l.name).every(l=>l.y>=110&&l.y+l.h<=678)&&append.some(l=>l.name&&l.y>=402),a.name+" sections")
   assert(append.length>10&&append.every(l=>l.x>=0&&l.y>=0&&l.x+l.w<=390&&l.y+l.h<=844),a.name)
   if(!theme){
    assert(apply({append}),a.name)
    undo()
    assert(JSON.stringify(doc)===before,'undo '+a.name)
   }
  }
 }
 $('assetOpen').click()
 $('assetKind').value='screen'
 $('assetKind').dispatchEvent(new Event('change'))
 assert($('assetGrid').children.length===12,'pagination')
 $('assetGrid').firstChild.click()
 assert(doc.layers.at(-1).group&&doc.layers.at(-1).group===doc.layers.at(-2).group,'group')
 undo()
 assert(JSON.stringify(doc)===before,'restore')
 for(const key of ['opal','prism','ice']){
  assert(glassPresets[key]&&$('glassPreset').querySelector('option[value='+key+']'),key)
  assert(apply({append:[{kind:'rect',x:0,y:0,w:100,h:100,color:'#ffffff',style:{glass:glassPresets[key]}}]}),key)
  undo()
 }
 return '2900 layouts, 100 undo, shelf, 3 materials'
}))
