// Run via ego-browser nodejs on a disposable local editor tab, with p and dir supplied.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const result=await p.evaluate(async()=>{
 window.confirm=()=>true
 const grid={...blank(),width:4000,height:2500,layers:Array.from({length:100000},(_,i)=>({
  kind:'rect',x:i%400*10,y:Math.floor(i/400)*10,w:8,h:8,color:'#335577'
 }))}
 const file=new File([JSON.stringify(grid)],'grid.json')
 const original=JSON.stringify,originalPaint=paint
 let writes=0,paints=0
 paint=()=>{paints++;originalPaint()}
 JSON.stringify=(v,...args)=>{
  if(v?.open?.layers?.length===100000)writes++
  return original(v,...args)
 }
 try{await readProject(file)}finally{JSON.stringify=original;paint=originalPaint}
 if(paints!==1||!autoFit)throw Error('redundant or unfitted redraw on open: '+paints)
 if(writes||doc.layers.length!==100000)throw Error('redundant serialization or failed open')
 const expected=projectBytes()
 if(!$('gzip')||$('gzip').hidden)throw Error('missing compression')
 const real=download
 let saved
 download=(blob,extension)=>{saved=new File([blob],'grid'+extension)}
 try{await $('gzip').onclick()}finally{download=real}
 if(saved.name!=='grid.inkplane.json.gz'||saved.size>expected.length/2)throw Error('archive')
 replaceDocument(example(),'temporary')
 await readProject(saved)
 const actual=projectBytes()
 if($('title').value!=='grid'||actual.length!==expected.length||actual.some((v,i)=>v!==expected[i]))throw Error('round trip')
 const before=doc
 const empty=JSON.stringify(blank())
 const over=new Blob([empty,new Uint8Array(maxProjectBytes+1-empty.length).fill(32)])
 const bomb=await new Response(over.stream().pipeThrough(new CompressionStream('gzip'))).blob()
 for(const bad of [saved.slice(0,-6),bomb,new Blob(['{"version":1}'])]){
  await readProject(new File([bad],'bad.inkplane.json.gz'))
  if(doc!==before||$('notice').hidden)throw Error('bad archive replaced document')
 }
 const book={version:2,active:1,frames:[blank(),example()]}
 const multi=await new Response(new Blob([JSON.stringify(book)]).stream().pipeThrough(new CompressionStream('gzip'))).blob()
 await readProject(new File([multi],'multi.inkplane.json.gz'))
 if(activeFrame!==1||$('boards').length!==2||doc.layers.length!==example().layers.length)throw Error('multi')
 let stale=false
 download=()=>{stale=true}
 try{
  const saving=$('gzip').onclick()
  changeFrame({frame:0})
  await saving
 }finally{download=real}
 if(stale||activeFrame!==0)throw Error('stale compressed save')
 return {plain:expected.length,gzip:saved.size,writes}
})
console.log(result)
{
 const report=await p.evaluate(async()=>{
  const n=44000,text='b'.repeat(1024)
  const simple={kind:'rect',x:1,y:2,w:10,h:10,color:'#aabbcc',text,hidden:true,style:{opacity:0}}
  const last={...newLayer('rect',20,20,150,90),style:{glass:{blur:0,refraction:60,highlight:90,tint:0}}}
  const source=new File([JSON.stringify({...blank(),layers:[...Array(n).fill(simple),last]})],'sparse-glass.json')
  if(source.size>maxProjectBytes)throw Error('oversize fixture')
  await readProject(source)
  if(doc.layers.length!==n+1||doc.layers[n].style.glass.blur!==0)throw Error('initial open')
  if(JSON.stringify(doc.layers[0].style)!=='{"opacity":0}')throw Error('unnecessary style defaults')
  const normalized=JSON.stringify(doc.layers[0]).length*n
  if(normalized<=maxProjectBytes)throw Error('normal project fits '+normalized)
  const saved=new File([projectBytes()],'compact-glass.json')
  if(!apply({open:blank()},-1))throw Error('blank')
  await readProject(saved)
  if(doc.layers.length!==n+1)throw Error('compact glass restore lost '+(n+1)+' layers, input '+source.size+' saved '+saved.size)
  if(doc.layers[0].style.opacity!==0||doc.layers[0].text!==text||doc.layers[n].style.glass.blur!==0||doc.layers[n].style.glass.tint!==0)throw Error('lost zeros')
  return {normalized,saved:saved.size,layers:doc.layers.length}
 })
 console.log('Compact glass restore',report)
}
