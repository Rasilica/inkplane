if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
console.log(await p.evaluate(async()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const before=doc,oldSelection=[...selection]
 const photo=document.createElement('canvas')
 photo.width=photo.height=40
 photo.getContext('2d').fillRect(0,0,40,40)
 for(const id of [81,82])pictures.set(id,{bitmap:photo})
 const image=(x,name)=>({kind:'image',name,x,y:10,w:40,h:40,color:'#000000',stroke:0,image:{id:x===10?81:82,zoom:100,fx:50,fy:50}})
 const names=()=>doc.layers.map(l=>l.name).join()
 const masks=()=>doc.layers.map(l=>l.style?.mask||'').join()
 try{
  check(apply({open:{version:1,width:120,height:60,background:'#ffffff',layers:[image(10,'a'),image(60,'b')]}},[0,1]),'open')
  check(!$('batchMask').hidden,'batch control')
  $('batchMaskShape').value='ellipse'
  $('batchMaskShape').onchange()
  check(masks()==='ellipse,ellipse'&&names()==='a,b'&&selection.size===2,'batch mask')
  check($('batchMaskShape').value==='ellipse','common value')
  check(doc.layers[1].image.id===82&&apply('undo'),'undo both')
  check(masks()===','&&names()==='a,b','undone')
  check(apply('redo')&&masks()==='ellipse,ellipse'&&names()==='a,b','redo keeps mask')
  choose([0])
  check($('batchMask').hidden,'single selection')

  const stripes={kind:'rect',x:0,y:0,w:60,h:60,color:'#ff0000',stroke:0}
  const pane={kind:'rect',x:20,y:5,w:80,h:50,color:'#ffffff',stroke:0}
  check(apply({open:{version:1,width:120,height:60,background:'#0000ff',layers:[stripes,pane]}},[1]),'open glass')
  const canvas=document.createElement('canvas')
  canvas.width=120;canvas.height=60
  const c=canvas.getContext('2d',{willReadFrequently:true})
  const pixels=()=>{c.clearRect(0,0,120,60);render(c,null,doc,null);return c.getImageData(0,0,120,60).data.join()}
  const flat=pixels()
  $('glassPreset').value='panel'
  $('glassPreset').onchange()
  check(doc.layers[1].style?.glass?.blur===8&&$('glassPreset').value==='panel','preset applied')
  check(pixels()!==flat,'preset changes render')
  check(apply('undo')&&!doc.layers[1].style?.glass&&pixels()===flat,'preset undo')
  return 'batch image mask and panel glass preset'
 }finally{
  apply({open:before},oldSelection)
  for(const id of [81,82])pictures.delete(id)
 }
}))
console.log(await p.evaluate(()=>{
 const points=[[0,0,0,0],[5000,5000,400,-300],[10000,10000,0,0]]
 if(!apply({open:{...blank(),layers:[{...newLayer('path',10,10,100,100),points,open:true,stroke:2}]}},0))throw Error('path')
 $('reversePath').click()
 if(pick().points[0][0]!==10000||pick().points[1][2]!==-400||!apply('undo')||doc.layers[0].points[0][0]!==0)throw Error('reverse')
 return 'reverse curve and undo OK'
}))
