if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
console.log(await p.evaluate(()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const layers=Array.from({length:2000},(_,i)=>({...newLayer(i%2?'ellipse':'rect',i%50*10,Math.floor(i/50)*10,10,10),color:'#000000',style:{opacity:i%101}}))
 const frame={...blank(),width:500,height:400,layers}
 check(apply({open:frame},-1),'open')
 zoom=1;paint()
 check(canvas.dataset.mode==='gpu','alpha not batched')
 const surface=document.createElement('canvas')
 surface.width=500;surface.height=400
 const c=surface.getContext('2d',{willReadFrequently:true})
 c.drawImage(editGPU.surface,0,0,500,400)
 const gpu=c.getImageData(0,0,500,400).data
 render(c,null,doc)
 const cpu=c.getImageData(0,0,500,400).data
 let worst=0
 for(const {x,y} of layers){
  const i=((y+5)*500+x+5)*4
  worst=Math.max(worst,Math.abs(gpu[i]-cpu[i]))
 }
 check(worst<=2,'opacity mismatch '+worst)
 const l={...layers[0],style:{glass:{blur:4,tint:20,highlight:60,refraction:20}}}
 check(apply({set:[0,l]},0)&&canvas.dataset.mode==='canvas','glass CPU fallback')
 let seen=0
 const put=c.putImageData
 c.putImageData=function(data,...args){if(data.data.buffer===wasm.memory.buffer)seen++;return put.call(this,data,...args)}
 filterPixels(c,wasm.glass,0,0,20,60,0,false,226,0,101)
 check(seen===1,'filter copied WASM buffer')
 return {centers:layers.length,worst,seen}
}))

// A plain 1.5x loupe should resolve the source at 2x device scale, without a low-res intermediate.
console.log(await p.evaluate(()=>{
 const out=document.createElement('canvas')
 out.width=400;out.height=240
 const c=out.getContext('2d',{willReadFrequently:true})
 c.scale(2,2)
 const lines=Array.from({length:100},(_,i)=>({...newLayer('rect',i*2,0,1,120),color:'#000000'}))
 const pane={...newLayer('rect',20,10,160,100),style:{glass:{blur:0,tint:0,highlight:0,refraction:0,magnification:150}}}
 render(c,null,{...blank(),width:200,height:120,layers:[...lines,pane]})
 const row=c.getImageData(0,120,400,1).data
 const sample=Array.from({length:6},(_,i)=>row[(200+i)*4])
 if(sample[1]>5||sample[4]<250)throw Error('soft loupe '+sample)
 return sample
}))
