// Prepend a disposable local Ego task with p pointing at the built editor.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const info=await p.evaluate(()=>{
 const check=(v,s)=>{if(!v)throw Error(s)}
 check($('copyStyle')&&$('pasteStyle'),'missing style actions')
 check(needsAngular({appearance:{style:{gradient:{kind:'angular'}}}}),'unsupported angular paste')
 const layer=x=>newLayer('rect',x,6,30,52)
 const sample={...layer(1),name:'Private',color:'#10c7c8',style:{glass:glassPresets.crystal,radius:9,rotation:-31,flipY:true}}
 const target={...layer(36),name:'Keep',style:{rotation:13,flipX:true,blur:4}}
 const other={...layer(70),style:{opacity:30}}
 const oval={...layer(110),kind:'ellipse'}
 check(apply({open:{...blank(),layers:[sample,target,other,oval]}},[0]),'setup')
 check(!$('copyStyle').disabled&&$('pasteStyle').disabled,'initial state')
 $('copyStyle').click()
 patch({color:'#000001'})
 choose([1,2])
 check($('copyStyle').disabled&&!$('pasteStyle').disabled,'target controls')
 const start=JSON.stringify(doc)
 $('pasteStyle').click()
 for(const i of [1,2]){
  const l=doc.layers[i]
  check(l.color===sample.color&&l.style.glass.dispersion===85&&l.style.radius===9&&!l.style.flipY&&!l.style.blur,'paint snapshot')
 }
 const one=doc.layers[1]
 check(one.name==='Keep'&&one.style.rotation===13&&one.style.flipX&&one.x===36,'keep target')
 const pasted=JSON.stringify(doc)
 $('pasteStyle').click()
 check(apply('undo',[1,2])&&JSON.stringify(doc)===start,'one undo')
 choose([1,3])
 $('pasteStyle').click()
 check(JSON.stringify(doc)===start,'radius invalid on ellipse, atomic failure')
 check(apply('redo',[1,2])&&JSON.stringify(doc)===pasted,'redo after rejection')
 check(apply({open:{...blank(),layers:[layer(1)]}},[0]),'new document')
 $('pasteStyle').click()
 check(pick()?.style.glass.lightAngle===300&&!JSON.stringify(doc).includes('Private'),'no identity')
 const text={...newLayer('text',20,40,150,48),name:'Title',text:'텍스트',style:{font:'serif',fontSize:27}}
 const linked={...layer(1),color:'#029977',link:['color','Main']}
 check(apply({open:{...blank(),layers:[linked,text]}},[0]),'linked setup')
 check($('pasteStyle').disabled&&!$('copyStyle').disabled,'linked destination blocked')
 $('copyStyle').click()
 choose([1])
 const old=JSON.stringify(doc)
 for(const opts of [{repeat:true},{isComposing:true}]){
  document.body.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,code:'KeyV',key:'v',ctrlKey:true,altKey:true,...opts}))
 }
 check(JSON.stringify(doc)===old,'repeat and composition ignored')
 $('pasteStyle').click()
 check(pick().color==='#029977'&&pick().style.fontSize===27&&pick().style.font==='serif'&&pick().text==='텍스트'&&!pick().link,'text and link excluded')
 check(apply({open:blank()},-1),'reset')
 return 'Style snapshot, multiple targets, rejection, undo, redo, reopen'
})
console.log(info)
