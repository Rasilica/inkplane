// Run via ego-browser nodejs with Inkplane open in the QA task space.
const task=await useTaskSpace('Inkplane 35-41')
const p=task.page('p1')
if(!(await p.url()).includes('/inkplane/target/qa41'))throw Error('QA only')
await p.reload()
const result=await p.evaluate(async ()=>{
 window.confirm=()=>true
 const layers=Array.from({length:100000},(_,i)=>({kind:'rect',x:i%400*3,y:Math.floor(i/400)*3,w:8,h:8,color:'#335577',text:'',bold:false,stroke:0}))
 if(!apply({open:{...blank(),layers}},99999))throw Error('open')
 const wasmBytes=wasm.memory.buffer.byteLength,first=doc.layers[0],times=[]
 for(let i=0;i<30;i++){
  const t=performance.now()
  patch({color:i%2?'#aa2200':'#aa3300'})
  void layerList.offsetHeight
  if(i>=5)times.push(performance.now()-t)
 }
 const reused=first===doc.layers[0],color=pick().color
 apply('undo',99999)
 const undoColor=pick().color
 apply('redo',99999)
 const redoColor=pick().color
 const start=performance.now(),bytes=projectBytes(),saveMs=performance.now()-start
 const again=performance.now(),copy=projectBytes(),repeatMs=performance.now()-again
 if(copy!==bytes)throw Error('repeated serialization')
 patch({color:'#ff2200'})
 if(projectBytes()===bytes)throw Error('stale bytes')
 const file=new File([bytes],'large.json')
 apply({open:example()},-1)
 await readProject(file)
 if(doc.layers.length!==100000||doc.layers.at(-1).color!==redoColor)throw Error('round trip')
 const peakBytes=wasm.memory.buffer.byteLength
 apply({open:example()},-1)
 return {saveMs,repeatMs,fileBytes:file.size,peakBytes,wasmBytes,ms:times.sort((a,b)=>a-b)[12],reused,color,undoColor,redoColor}
})
console.log(result)
if(!result.reused||result.color!=='#aa2200'||result.undoColor!=='#aa3300'||result.redoColor!==result.color)throw Error('single layer transfer')
