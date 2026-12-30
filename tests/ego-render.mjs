// Prepend an Ego QA Page p with the local editor open on a disposable project.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
{
 const result=await p.evaluate(async()=>{
  const layer={kind:'rect',x:2,y:5,w:8,h:8,color:'#42b794'}
  const layers=Array.from({length:10000},(_,i)=>i===13?{...layer,kind:'ellipse',hidden:true,text:'t',bold:true,stroke:2}:layer)
  const normal={...blank(),layers}
  const run=async(input,shouldReuse)=>{
   const file=new File(['\ufeff'+JSON.stringify(input)],'test.inkplane.json')
   const parse=JSON.parse
   let large=0
   JSON.parse=(s,...args)=>{if(s.length>500000)large++;return parse(s,...args)}
   try{await readProject(file)}finally{JSON.parse=parse}
   const n=wasm.preview(0),expected=new Uint8Array(wasm.memory.buffer,wasm.buffer(0),n).slice()
   if(JSON.stringify(doc)!==new TextDecoder().decode(expected))throw Error('editor view differs from Rust')
   const encoded=projectBytes()
   if(encoded.length!==n||!encoded.every((v,i)=>v===expected[i]))throw Error('WASM mismatch: '+JSON.stringify(input.layers[1]))
   if(shouldReuse&&large!==1)throw Error('large JSON parses: '+large)
  }
  await run(normal,true)
  await run(JSON.parse(new TextDecoder().decode(projectBytes())),true)
  const variants=[null,{}, {opacity:null,radius:0},{radius:8192,opacity:0},{opacity:100},{opacity:82,radius:1}]
  const styled={...normal,layers:layers.map((l,i)=>({...l,style:variants[i%variants.length]}))}
  const mixed={...styled,layers:styled.layers.map((l,i)=>({
   ...l,...(i%3?{name:i%3===1?'Dial / 바늘 🎛 '+i:null}:{})
  }))}
  await run(mixed,true)
  const original=doc
  for(const invalid of ['"name":""','"name":"a","name":"b"','"name":"a\\nb"']){
   const bad=JSON.stringify(mixed).replace('"name":"Dial / 바늘 🎛 1"',invalid)
   await readProject(new File([bad],'bad-name.json'))
   if(doc!==original)throw Error('replaced document with '+invalid)
  }
  await run(styled,true)
  if(!$('undo').disabled||doc.layers[3].style.opacity!==0||doc.layers[4].style.opacity!==100)throw Error('open state')
  const good=doc,strings=JSON.stringify(styled)
  if(new Set(doc.layers.map(l=>l.style)).size!==5)throw Error('repeated style allocations')
  for(const bad of ['"radius":8193','"radius":1,"radius":8','"unknown":1']){
   await readProject(new File([strings.replace('"radius":8192',bad)],'invalid.json'))
   if(doc!==good)throw Error('accepted '+bad)
  }
  choose(3)
  patch({style:{opacity:48,radius:4}})
  if(doc.layers[9].style.opacity!==0||good.layers[3].style.opacity!==0)throw Error('shared style changed')
  if(!apply('undo',3)||pick().style.opacity!==0||pick().style.radius!==8192)throw Error('styled undo')
  $('dirty').hidden=true
  for(const extras of [{style:{rotation:0,opacity:30}},{style:{glass:glassPresets.clear}},{jump:'next'},{points:[],group:null,style:null},{kind:'path',points:[[0,0,0,0],[10000,0,0,0],[5000,5000,0,0]]}]){
   const changed=layers.slice()
   changed[1]={...layer,...extras}
   await run({...normal,layers:changed},false)
  }
  await run({...normal,layers:layers.map((l,i)=>({...l,style:{
   radius:l.kind==='ellipse'?0:i%8193,opacity:i%101
  }}))},true)
  const before=doc
  await readProject(new File([JSON.stringify(normal).replace('"x":2','"x":88,"x":2')],'duplicate.json'))
  if(doc!==before)throw Error('invalid file replaced doc')
  return 'canonical, sparse, BOM, styles, path, jump, duplicate invalid'
 })
 console.log(result)
}
{
 const result=await p.evaluate(async()=>{
  const run=(n,width)=>new File([JSON.stringify({...blank(),width,height:900,layers:Array.from({length:n},(_,i)=>({kind:'rect',x:i%100*3,y:i%90,w:5,h:5,color:'#334477'}))})],'perf.inkplane.json')
  const paints=[],origin=paint,confirmBefore=window.confirm
  paint=(...args)=>{paints.push([zoom,doc.width,doc.layers.length]);return origin(...args)}
  const check=(v,m)=>{if(!v)throw Error(m)}
  try{
   const f=run(10000,1410)
   for(const [file,n,width] of [[f,10000,1410],[f,10000,1410],[run(5,410),5,410]]){
    paints.length=0
    setTool('hand');magnify(.6);paints.length=0
    await readProject(file)
    check(autoFit&&tool==='select'&&doc.layers.length===n&&doc.width===width&&$('dirty').hidden,'state')
    check(paints.length===1&&paints[0][0]===zoom&&paints[0][1]===width,'paint count: '+JSON.stringify(paints))
   }
   const old=doc
   window.confirm=()=>false
   $('dirty').hidden=false
   await readProject(f)
   check(doc===old&&!$('dirty').hidden,'cancel')
   $('dirty').hidden=true
   await readProject(new File(['{"version":1}'],'bad.json'))
   check(doc===old,'invalid load')
   return '3 opens 3 final paints, cancel/invalid unchanged'
  }finally{paint=origin;window.confirm=confirmBefore}
 })
 console.log(result)
}
{
 const report=await p.evaluate(()=>{
  const check=(ok,name)=>{if(!ok)throw Error(name)}
  const grid={...blank(),width:4000,height:2500,layers:Array.from({length:100000},(_,i)=>({kind:i%97?'rect':'ellipse',x:i%400*10,y:Math.floor(i/400)*10,w:8,h:8,color:'#335577'}))}
  const frame={...blank(),width:720,height:420,layers:[
   {...newLayer('rect',-20,1,80,80),color:'#455533'},
   {...newLayer('ellipse',82,-1,26,90),color:'#2cabcb'},
   {...newLayer('rect',272,50,8,8),color:'#ff4466'},
   {...newLayer('rect',120,50,28,26),color:'#5555ee',style:{shadow:14,rotation:139}},
   {...newLayer('rect',80,80,14,10),color:'#228822',style:{blur:4}},
   {...newLayer('rect',126,106,120,8),color:'#121212',style:{rotation:45}},
   ...Array.from({length:2400},(_,i)=>newLayer('rect',500+i,210,60,60))
  ]}
  const el=document.createElement('canvas');el.width=350;el.height=243
  const c=el.getContext('2d',{willReadFrequently:true})
  const counted=draw
  let n=0
  draw=(...args)=>{n++;counted(...args)}
  try{
   c.setTransform(4,0,0,4,-250,-500)
   render(c,null,grid)
   const drawn=n
   const px=c.getImageData(0,0,350,243).data
   check(px.some(v=>v===51),'grid paint')
   const exhaustive=()=>{
    c.save()
    const view=c.getTransform()
    c.fillStyle=frame.background
    c.fillRect(0,0,frame.width,frame.height)
    c.beginPath();c.rect(0,0,frame.width,frame.height);c.clip()
    for(const [i,l] of frame.layers.entries()){
     if(i===2){c.save();c.translate(-210,5)}
     counted(c,l,view,frame)
     if(i===2)c.restore()
    }
    c.restore()
   }
   check(apply({open:frame},2),'preview')
   for(const scale of [1.35,2,3.14]){
    for(const tx of [-60.3,7.5]){
     c.setTransform(scale,0,0,scale,tx,-20.25)
     const read=(d)=>{
      c.save();c.resetTransform();c.clearRect(0,0,350,243);c.restore()
      if(d)render(c,{moving:true,dx:-210,dy:5},d)
      else exhaustive()
      return c.getImageData(0,0,350,243).data
     }
     const small=read(),large=read(frame)
     check(large.every((v,i)=>v===small[i]),'visible pixels differ')
     check(large.some((v,i)=>!(i%4)&&v===255&&large[i+1]===68),'dragged layer missing')
    }
   }
   check(drawn>0&&drawn<5000,'offscreen draws '+drawn)
   return {drawn,compared:6}
  }finally{draw=counted}
 })
 console.log(report)
}
{
 const results=await p.evaluate(async()=>{
  const check=(ok,name)=>{if(!ok)throw Error(name)}
  const frame={...blank(),layers:[newLayer('rect',80,70,120,110)]}
  check(apply({open:frame},0),'setup')
  fit()
  const b=canvas.getBoundingClientRect(),x=120,y=110
  const raw=(dx,dy)=>({pointerId:7,clientX:b.x+ox+(x+dx)*zoom,clientY:b.y+oy+(y+dy)*zoom,altKey:true})
  const original=paint
  let draws=0
  paint=()=>{draws++;original()}
  const frameEnd=()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))
  try{
   drag={id:7,x,y,moving:true,dx:0,dy:0,rawX:0,rawY:0}
   for(let i=1;i<=25;i++)canvas.onpointermove(raw(i,2*i))
   check(drag.dx===25&&drag.dy===50,'sync coords')
   await frameEnd()
   const moves=draws
   draws=0
   canvas.onpointermove(raw(27,52));canvas.onpointerup(raw(27,52))
   canvas.onlostpointercapture(raw(27,52))
   check(pick().x===107&&pick().y===122&&!drag,'release')
   await frameEnd()
   const release=draws
   check(apply('undo',0)&&pick().x===80,'undo')
   draws=0
   drag={id:7,x,y,moving:true,dx:0,dy:0,rawX:0,rawY:0}
   canvas.onpointermove(raw(112,43));canvas.onpointercancel(raw(112,43))
   await frameEnd()
   check(pick().x===80&&!drag,'cancel')
   const cancel=draws
   draws=0
   const initial=zoom
   for(let i=0;i<15;i++)canvas.onwheel({preventDefault(){},deltaY:2,offsetX:200,offsetY:100})
   await frameEnd()
   check(Math.abs(zoom-initial*Math.exp(-.06))<.0001,'wheel state')
   const wheels=draws
   check(moves===1&&release===1&&cancel===1&&wheels===1,'extra paints '+[moves,release,cancel,wheels])
   return {moves,release,cancel,wheels}
  }finally{paint=original;drag=null;$('dirty').hidden=true}
 })
 console.log(results)
}

const report=[]
try{
 for(const z of [1,2,1,1.5]){
  await p.cdp('Emulation.setDeviceMetricsOverride',{width:1380,height:840,deviceScaleFactor:z,mobile:false})
  await p.waitForFunction(z=>devicePixelRatio===z,z)
  await p.snapshot()
  const state=await p.evaluate(async ()=>{
   paint()
   await new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(done))))
   return [devicePixelRatio,canvas.width,Math.round(canvas.clientWidth*devicePixelRatio),canvas.height,Math.round(canvas.clientHeight*devicePixelRatio)]
  })
  report.push(state)
 }
}finally{await p.cdp('Emulation.clearDeviceMetricsOverride')}
console.log(JSON.stringify(report))
if(report.some(([z,w,x,h,y])=>w!==x||h!==y))throw Error('stale backing store after density change')
{
 const result=await p.evaluate(()=>{
  const c=document.createElement('canvas').getContext('2d',{willReadFrequently:true})
  c.canvas.width=350;c.canvas.height=243
  const ramp={kind:'linear',angle:37,end:'#0011ff',stops:[]}
  const style={radius:3,gradient:ramp,flipX:true,opacity:65}
  const base=Array.from({length:10000},(_,i)=>({...newLayer(i%2?'rect':'ellipse',i%100*10,Math.floor(i/100)*10,8,8),style:i%2?style:{blend:'screen'}}))
  const img=document.createElement('canvas')
  img.width=64;img.height=32
  img.getContext('2d').fillRect(0,0,40,32)
  pictures.set('viewport-test',{bitmap:img})
  const image={...newLayer('image',397,212,28,36),image:{id:'viewport-test',zoom:140,fx:45,fy:60},style:{flipX:true,radius:6}}
  const effects=[
   image,{...image,x:700},
   {...newLayer('rect',446,208,20,56),style:{rotation:58}},
   {...newLayer('rect',376,178,12,20),style:{shadow:12}},
   {...newLayer('ellipse',452,215,7,10),style:{blur:15}},
   {...newLayer('rect',300,150,48,50),style:{mask:'ellipse',opacity:50}},
   {...newLayer('rect',375,232,60,10),style:{glass:glassPresets.clear}},
  ]
  const frame={...blank(),width:1000,height:1000,layers:[...base,...effects]}
  const original=draw
  let count=0
  try{
   c.setTransform(4,0,0,4,-1452.5,-760.25)
   draw=(...args)=>{count++;original(...args)}
   render(c,null,frame)
   const image=()=>c.getImageData(0,0,c.canvas.width,c.canvas.height).data
   const optimized=image()
   c.save();c.fillStyle=frame.background;c.fillRect(0,0,1000,1000)
   const view=c.getTransform()
   for(const layer of frame.layers)original(c,layer,view,frame)
   c.restore()
   if(!image().every((v,i)=>v===optimized[i]))throw Error('styled viewport pixels changed')
   if(count>105||count<30)throw Error('styled viewport submitted '+count+' / '+frame.layers.length)
   return count
  }finally{draw=original;pictures.delete('viewport-test')}
 })
 console.log('Styled viewport draws',result)
}
{
 const result=await p.evaluate(()=>{
  const n=2400,plain=newLayer('rect',5,5,50,35)
  const frame={...blank(),width:320,height:200,layers:[...Array(n).fill(plain),{...plain,style:{radius:12}}]}
  const check=(cond,msg)=>{if(!cond)throw Error(msg)}
  const oldZoom=zoom,oldCreate=createGPU
  let released=0,attempts=0
  try{
   zoom=.5
   check(apply({open:frame},n),'mixed open')
   const bytes=new TextEncoder().encode(JSON.stringify(plain))
   const ptr=wasm.buffer(bytes.length)
   new Uint8Array(wasm.memory.buffer,ptr,bytes.length).set(bytes)
   check(wasm.valid_asset(),'fixture layer')
   check(!paintBatch()&&!paintBatch(),'unexpected GPU on mixed')
   check(wasm.valid_asset(),'retried unsupported transfer')
   editGPU?.release()
   editGPU=undefined;painted=undefined
   createGPU=()=>{attempts++;return attempts===1?null:{surface:document.createElement('canvas'),release(){released++},draw(_,data){return data.length===(n+1)*20}}}
   patch({style:undefined})
   check(attempts===1&&paintBatch()&&attempts===2,'failed context must be retried on a supported frame')
   patch({style:{radius:3}})
   check(released===1&&!editGPU&&canvas.dataset.mode==='canvas','mixed frame kept old raster')
   return {attempts,released}
  }finally{
   createGPU=oldCreate;zoom=oldZoom
   apply({open:blank()},-1)
  }
 })
 console.log('GPU fallback',result)
}
{
 const count=await p.evaluate(()=>{
  const create=createGPU,prev=zoom
  try{
   let attempts=0
   createGPU=()=>{attempts++;return null}
   zoom=.5
   const l=newLayer('rect',1,2,20,22)
   const frame={...blank(),width:350,height:260,layers:Array(2400).fill(l)}
   if(!apply({open:frame},0))throw Error('plain open')
   for(let i=0;i<50;i++)if(paintBatch())throw Error('unexpected GPU')
   if(attempts!==2)throw Error('unavailable context attempts '+attempts)
   patch({color:'#202020'})
   if(attempts!==3)throw Error('did not retry new document')
   return attempts
  }finally{createGPU=create;zoom=prev;apply({open:blank()},-1)}
 })
 console.log('GPU tried twice on one frame and retried on edit',count)
}
{
 const info=await p.evaluate(()=>{
  const create=createGPU,prev=zoom
  let attempts=0,releases=0
  try{
   createGPU=()=>({surface:document.createElement('canvas'),draw(){attempts++;return false},release(){releases++}})
   zoom=.5
   const l=newLayer('ellipse',15,10,60,50)
   if(!apply({open:{...blank(),width:320,height:200,layers:Array(2300).fill(l)}},0))throw Error('ellipse open')
   for(let i=0;i<20;i++)if(paintBatch())throw Error('failed GPU drew')
   if(attempts!==2||releases!==2)throw Error('failed draws, releases '+[attempts,releases])
   return {attempts,releases}
  }finally{createGPU=create;zoom=prev;apply({open:blank()},-1)}
 })
 console.log('GPU draw retry',info)
}
const memory=await p.evaluate(async()=>{
 const assert=(v,msg)=>{if(!v)throw Error(msg)}
 if(!ArrayBuffer.prototype.transfer)return 'optional API unavailable'
 const original=projectSource,seen=[]
 projectSource=async(...args)=>{
  const a=await original(...args)
  seen.push(a)
  return a
 }
 try{
  const shape={...newLayer('rect',10,10,10,10),style:{opacity:0}}
  const ok=new File([JSON.stringify({...blank(),layers:[shape]})],'ok.json')
  await readProject(ok)
  assert(doc.layers.length===1&&doc.layers[0].style.opacity===0,'read')
  assert(seen.at(-1).byteLength===0,'input not released')
  const saved=projectBytes()
  await readProject(new File([new Uint8Array([0xff])],'bad.json'))
  assert(seen.at(-1).byteLength===0&&doc.layers.length===1,'invalid read')
  const gzip=await new Response(ok.stream().pipeThrough(new CompressionStream('gzip'))).blob()
  await readProject(new File([gzip],'ok.json.gz'))
  assert(seen.at(-1).byteLength===0&&doc.layers.length===1,'gzip read')
  await Promise.all([readProject(ok),readProject(ok)])
  assert(seen.slice(-2).every(t=>t.byteLength===0),'superseded read')
  assert((await ok.arrayBuffer()).byteLength===ok.size&&saved.byteLength>0,'modified original')
  const borrowed=await ok.arrayBuffer()
  const foreign=new File([borrowed],'custom.json')
  foreign.arrayBuffer=async()=>borrowed
  await readProject(foreign)
  assert(borrowed.byteLength===ok.size,'caller buffer detached')
  const transfer=ArrayBuffer.prototype.transfer
  try{
   ArrayBuffer.prototype.transfer=undefined
   await readProject(ok)
   assert(seen.at(-1).byteLength===ok.size&&doc.layers[0].style.opacity===0,'fallback read')
  }finally{ArrayBuffer.prototype.transfer=transfer}
  return seen.map(a=>a.byteLength)
 }finally{projectSource=original}
})
console.log('Read buffer lifetime',memory)
