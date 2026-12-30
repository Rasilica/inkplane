// Run on a disposable local build. Never touch user projects.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
console.log(await p.evaluate(()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const change=(id,value)=>{const el=$(id);el.value=value;el.onchange({target:el})}
 const rect=newLayer('rect',10,10,100,50)
 const open=(layers,i=-1)=>check(apply({open:{...blank(),width:300,height:300,layers}},i),'open')
 open([rect],0)
 change('pinX','end')
 change('pinY','stretch')
 paper(380,330,'#ffffff')
 check(doc.layers[0].x===90&&doc.layers[0].h===80,'pins')
 check(apply('undo')&&doc.layers[0].x===10&&doc.layers[0].h===50,'pin history')
 open([rect,rect])
 change('axis','row')
 change('padding',10)
 change('gap',10)
 change('justify','center')
 check(doc.layers[0].x===45&&doc.layers[1].x===155,'justify')
 change('lineGap',27)
 $('flowWrap').click()
 paper(200,300,'#ffffff')
 check(doc.layers[1].y===87&&doc.layers[1].x===50,'responsive line')
 check(apply('undo')&&doc.layers[1].x===155,'undo resize')
 open([{...rect,group:1},{...rect,group:1,w:40}])
 change('axis','row')
 change('inner','column')
 change('innerAlign','end')
 change('innerGap',6)
 check(doc.layers[1].x===76&&doc.layers[1].y===72,'inner')
 check(apply({open:JSON.parse(JSON.stringify(doc))},-1)&&doc.layout.innerGap===6,'reopen')
 const token={...rect,link:['color','Ink']}
 const button={...rect,x:22,name:'CTA',link:['component','Button']}
 open([token,{...token,x:50},button,rect],0)
 loadLibrary(JSON.stringify(['Day','Night'].flatMap((mode,i)=>[
  {mode:'color',name:'Ink / '+mode,value:i?'#123456':'#ffffff'},
  {mode:'component',name:'Button / '+mode,value:{...rect,w:i?142:120}}
 ])))
 $('themeMode').value='Night'
 $('applyTheme').click()
 check(doc.layers[0].color==='#123456'&&doc.layers[1].color==='#123456'&&doc.layers[2].w===142&&doc.layers[2].x===22&&doc.layers[2].name==='CTA'&&doc.layers[3].color===rect.color,'night')
 check(apply('undo')&&doc.layers[0].color===rect.color&&doc.layers[2].w===100,'theme undo')
 check(apply('redo')&&doc.layers[2].w===142,'theme redo')
 $('themeMode').value='Day'
 $('applyTheme').click()
 check(doc.layers[0].color==='#ffffff'&&doc.layers[2].w===120&&doc.layers[2].link[1]==='Button','day')
 return 'nested layout, wrapping, theme, history OK'
}))

console.log(await p.evaluate(()=>{
 const rect={...newLayer('rect',0,0,20,20),link:['color','Label']}
 if(!apply({open:{...blank(),layers:[rect]}},0))throw Error('open token')
 const token=(name,value)=>({mode:'color',name,value})
 const ink=token('Ink / Day','#336699')
 const label=token('Label / Day',{ref:'Ink / Day'})
 loadLibrary(JSON.stringify([label,ink]))
 $('applyTheme').click()
 if(pick().color!==ink.value)throw Error('alias')
 const previous=library
 for(const value of [{ref:'Label / Day'},{ref:'Missing'},{ref:'Ink / Day',other:true}]){
  try{loadLibrary(JSON.stringify([label,token(ink.name,value)]))}catch{continue}
  throw Error('invalid ref accepted')
 }
 if(library!==previous)throw Error('replaced library')
 $('linkName').value='Secondary'
 $('linkMode').value='color'
 $('variant').value='Day'
 $('colorSource').value='Label / Day'
 $('capture').click()
 const saved=JSON.stringify(library)
 const updated=JSON.parse(saved)
 updated[1].value='#bb2200'
 loadLibrary(JSON.stringify(updated))
 useEntry(library[2])
 if(pick().color!=='#bb2200'||pick().link[1]!=='Secondary / Day'||library[2].value.ref!=='Label / Day')throw Error('alias capture')
 return 'chained color variables, save, update, invalid aliases OK'
}))
