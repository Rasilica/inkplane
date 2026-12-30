// Run with the editor already open in an isolated local Ego task.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const chroma=await p.evaluate(()=>{
 const check=(x,msg)=>{if(!x)throw Error(msg)}
 const create=templates.find(([title])=>title==='Chroma')?.[1]
 check(create,'missing Chroma')
 const frame=create(),{layers}=frame
 check(frame.width===840&&frame.height===1080&&layers.length<=100,'poster')
 check(layers.every(l=>l.kind!=='image'&&l.name&&!l.image&&l.style?.gradient?.kind!=='angular'),'editable optics')
 check(new Set(layers.map(l=>l.name)).size===layers.length,'unique names')
 check(layers.every(l=>l.x>=0&&l.y>=0&&l.x+l.w<=frame.width&&l.y+l.h<=frame.height),'bounds')
 check(layers.filter(l=>l.kind==='path'&&l.open&&l.stroke).length>=32,'spectrum')
 check(layers.some(l=>l.kind==='text'&&l.text==='Chroma'),'title')
 const lens=layers.findIndex(l=>l.name==='Lens / Glass')
 const pane=layers[lens]
 check(pane?.kind==='ellipse'&&pane.style.glass.dispersion>0&&pane.style.glass.magnification===145,'lens')
 const lensGroup=layers.filter(l=>l.group===pane.group)
 check(lensGroup.length>=5&&lensGroup.every(l=>l.name.startsWith('Lens /')),'coherent lens group')
 check(apply({open:frame},[lens]),'open poster')
 const before=JSON.stringify(doc)
 choose(lens)
 move(-28,0)
 check(doc.layers.every((l,i)=>l.x===layers[i].x-(l.group===pane.group?28:0)),'lens stays together')
 check(apply('undo',[lens])&&before===JSON.stringify(doc),'move undo')
 styleChange('glass',{...pick().style.glass,lightAngle:180,dispersion:0})
 check(pick().style.glass.dispersion===0,'edit lens')
 check(apply('undo',[lens])&&before===JSON.stringify(doc),'undo')
 check(apply('redo',[lens])&&pick().style.glass.lightAngle===180,'redo')
 check(create().layers[lens].style.glass.dispersion>0,'independent template')
 check(apply({open:blank()},-1),'reset')
 return {count:layers.length,lens}
})
console.log('Chroma layers and optics',chroma)
