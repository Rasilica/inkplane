// Prepend a local QA Ego page p with the editor already open.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const radioResult=await p.evaluate(()=>{
 const check=(ok,reason)=>{if(!ok)throw Error(reason)}
 const create=templates.find(([title])=>title==='Field Radio')?.[1]
 check(create,'missing Field Radio')
 const frame=create(),other=create()
 check(frame.width===1080&&frame.height===760&&!frame.assets,'frame size or assets')
 const layers=frame.layers
 check(layers.every(l=>l.kind!=='image'&&l.name&&l.name.length<=80),'editable named layers')
 check(new Set(layers.map(l=>l.name)).size===layers.length,'duplicate names')
 check(new Set(layers.map(l=>l.group).filter(Boolean)).size>=5,'missing groups')
 check(layers.filter(l=>l.kind==='ellipse'&&l.name.startsWith('Speaker /')).length>=300,'individual grille')
 for(const kind of ['linear','angular'])check(layers.some(l=>l.style?.gradient?.kind===kind),kind)
 for(const key of ['glass','innerShadow','border'])check(layers.some(l=>l.style?.[key]),key)
 const index=name=>layers.findIndex(l=>l.name===name)
 const needle=index('Tuner / Needle'),frequency=index('Tuner / Frequency')
 check(needle>=0&&layers[frequency]?.text==='96.4','tuning')
 const mid=l=>l.x+l.w/2
 const glass=layers[index('Tuner / Glass')]
 const start=mid(layers[index('Tuner / Scale 88')]),end=mid(layers[index('Tuner / Scale 108')])
 check(start-glass.x>=22&&glass.x+glass.w-end>=22,'tuning scale margin')
 check(Math.abs(mid(layers[needle])-start-(end-start)*(Number(layers[frequency].text)-88)/20)<=1,'needle position')
 check(JSON.stringify(other)===JSON.stringify(frame)&&other.layers[needle]!==layers[needle],'independent documents')
 check(apply({open:frame},[frequency]),'Rust validation')
 const before=JSON.stringify(doc)
 patch({text:'98.8'})
 check(pick()?.text==='98.8'&&pick()?.name==='Tuner / Frequency','text')
 choose([needle])
 const x=pick().x
 move(3,0)
 check(pick().x===x+3&&doc.layers[frequency].text==='98.8','move')
 undo();undo()
 check(JSON.stringify(doc)===before,'undo')
 check(apply({open:blank()},-1),'reset')
 return [layers.length,needle,frequency]
})
console.log('Radio parts, names, effects, groups and edit history',radioResult)
