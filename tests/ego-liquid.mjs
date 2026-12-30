if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
console.log(await p.evaluate(()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const {width:w,height:h}={width:233,height:175}
 const t=document.createElement('canvas')
 t.width=w;t.height=h
 const c=t.getContext('2d',{willReadFrequently:true})
 const result=[]
 for(const ellipse of [false,true])for(const preset of ['liquid','crystal']){
  const g=glassPresets[preset]
  check(g&&$('glassGPU'),'liquid controls')
  const fill=c.createLinearGradient(0,0,w,h)
  fill.addColorStop(0,'#ff0088');fill.addColorStop(1,'#0180fc')
  c.fillStyle=fill;c.fillRect(0,0,w,h)
  c.fillStyle='#17ff87';c.fillRect(8,0,20,h)
  const before=c.getImageData(0,0,w,h)
  check(previewGlass(c,g,32,ellipse),'webgl')
  const fast=c.getImageData(0,0,w,h).data
  c.putImageData(before,0,0)
  filterPixels(c,wasm.glass,0,0,g.refraction,g.highlight,32,ellipse,g.lightAngle+1,g.dispersion,g.saturation+1||101)
  const ref=c.getImageData(0,0,w,h).data
  let max=0,total=0
  for(let i=0;i<ref.length;i++){
   const d=Math.abs(ref[i]-fast[i])
   max=Math.max(max,d);total+=d
  }
  result.push({ellipse,preset,max,mean:total/ref.length})
  check(max<=5&&total/ref.length<.4,JSON.stringify(result))
 }
 return result
}))

console.log(await p.evaluate(()=>{
 const pane={...newLayer('rect',10,10,150,90),style:{radius:18,glass:glassPresets.liquid}}
 const stripe={...newLayer('rect',30,0,30,140),color:'#9900cc'}
 if(!apply({open:{...blank(),width:190,height:140,layers:[stripe,pane]}},1))throw Error('scene')
 const offscreen=document.createElement('canvas')
 offscreen.width=190;offscreen.height=140
 const output=offscreen.getContext('2d')
 const reference=()=>{render(output,null,doc);return offscreen.toDataURL()}
 const before=reference()
 const screen=canvas.toDataURL()
 let calls=0
 const draw=lensGPU.draw
 lensGPU.draw=(...args)=>{calls++;return draw(...args)}
 $('glassGPU').click()
 if(!calls||$('glassPreset').value!=='liquid')throw Error('editor preview')
 const count=calls
 if(reference()!==before||count!==calls)throw Error('export path changed')
 lensGPU.draw=()=>false
 paint()
 if($('glassGPU').checked||!$('glassGPU').disabled||canvas.toDataURL()!==screen)throw Error('fallback changed')
 lensGPU.draw=draw
 return 'preview, export isolation and GPU failure fallback OK'
}))
