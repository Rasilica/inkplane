// Run only in a disposable Ego tab with a local build of the editor.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const result=await p.evaluate(()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const make=templates.find(([name])=>name==='Glass Lab')?.[1]
 check(make,'Glass Lab template missing')
 const frame=make(),{layers}=frame
 check(frame.width===1280&&frame.height===800&&layers.length<=128,'material board')
 check(layers.every(l=>l.name&&l.kind!=='image'&&!l.image&&l.style?.gradient?.kind!=='angular'),'editable layers')
 check(layers.every(l=>l.x>=0&&l.y>=0&&l.x+l.w<=1280&&l.y+l.h<=800),'bounds')
 check(new Set(layers.map(l=>l.name)).size===layers.length,'unique names')
 const names=['Frosted','Vibrant','Magnifier','Monochrome']
 const ids=names.map(name=>layers.findIndex(l=>l.name===name+' / Glass'))
 check(ids.every(i=>i>=0)&&layers.filter(l=>l.style?.glass).length===4,'four materials')
 const panes=ids.map(i=>layers[i])
 check(new Set(panes.map(l=>l.group)).size===4,'separate samples')
 check(panes.every((l,i)=>l.x===74+i*290&&l.y===232&&l.w===262&&l.h===326&&l.style.radius===72),'spacing')
 check(panes[0].style.glass.blur===18&&panes[1].style.glass.saturation===165,'frost and saturation')
 check(panes[2].style.glass.magnification===145&&panes[3].style.glass.saturation===0,'lens and monochrome')
 check(apply({open:frame},[ids[1]]),'open')
 const before=JSON.stringify(doc)
 choose(0)
 check(single()===0,'background must be separate from the heading')
 move(1,0)
 check(doc.layers[0].x===1&&doc.layers[1].x===layers[1].x,'move background only')
 check(apply('undo',[ids[1]])&&JSON.stringify(doc)===before,'background undo')
 copyStyle()
 choose([ids[3]])
 pasteStyle()
 check(pick().style.glass.saturation===165&&pick().name==='Monochrome / Glass','style copy')
 check(apply('undo',[ids[3]])&&JSON.stringify(doc)===before,'atomic undo')
 check(make().layers[ids[3]].style.glass.saturation===0,'independent materials')
 check(apply({open:blank()},-1),'reset')
 return {count:layers.length,ids}
})
console.log('Glass Lab',result)
