// Prepend a disposable local Ego task with p pointing at the built editor.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
try{
 await p.cdp('Emulation.setDeviceMetricsOverride',{width:390,height:760,deviceScaleFactor:1,mobile:false})
 await p.snapshot()
 const result=await p.evaluate(async()=>{
  const check=(ok,msg)=>{if(!ok)throw Error(msg)}
  const gallery=$('gallery'),dialog=$('library')
  const tick=()=>new Promise(done=>requestAnimationFrame(done))
  const wait=async test=>{
   for(let i=0;i<20;i++){await tick();if(test())return}
   throw Error('gallery did not settle')
  }
  const thumbs=()=>Array.from(gallery.querySelectorAll('canvas'))
  const rendered=()=>thumbs().filter(c=>c.width&&c.height)
  const visible=c=>{
   const a=c.getBoundingClientRect(),b=dialog.getBoundingClientRect()
   return a.top<b.bottom-2&&a.bottom>b.top+2
  }
  const ready=()=>thumbs().some(visible)&&thumbs().filter(visible).every(c=>c.width&&c.height)
  const open=()=>$('templates').click()
  open()
  check(dialog.open&&gallery.children.length===templates.length,'immediate controls')
  await wait(ready)
  const count=rendered().length
  check(count>0&&count<templates.length,'offscreen previews '+count+'/'+templates.length)
  const last=gallery.lastElementChild
  last.focus()
  await wait(()=>last.firstChild.width&&visible(last.firstChild))
  const bytes=()=>rendered().reduce((s,c)=>s+c.width*c.height*4,0)
  const shown=bytes()
  dialog.close()
  open()
  await wait(ready)
  await tick()
  check(dialog.open&&ready(),'rapid reopen')
  dialog.close()
  await wait(()=>bytes()===0)
  open()
  dialog.close()
  await tick();await tick();await tick()
  check(!dialog.open&&bytes()===0,'late draw')
  open()
  last.click()
  const [name,make]=templates.at(-1),expected=make()
  check($('title').value===name&&doc.layers.length===expected.layers.length&&
   doc.layers.every((l,i)=>l.name===expected.layers[i].name&&l.kind===expected.layers[i].kind),'choose before paint')
  await wait(()=>bytes()===0)
  check(apply({open:blank()},-1),'reset')
  return {count,shown,closed:bytes()}
 })
 console.log('Visible gallery previews',result)
}finally{await p.cdp('Emulation.clearDeviceMetricsOverride')}

await p.reload();await p.snapshot()
try{
 await p.cdp('Emulation.setDeviceMetricsOverride',{width:1440,height:968,deviceScaleFactor:1,mobile:false})
 await p.snapshot()
 const cache=await p.evaluate(async()=>{
  const dialog=$('library'),all=()=>[...$('gallery').querySelectorAll('canvas')]
  const decode=window.createImageBitmap,orig=ImageBitmap.prototype.close,encoder=HTMLCanvasElement.prototype.toBlob
  const tick=()=>new Promise(done=>requestAnimationFrame(done))
  const wait=async test=>{for(let i=0;i<100;i++){await tick();if(test())return}throw Error('timeouts '+[enc,ready,closed,pending.length,all().map(x=>x.width)])}
  const open=()=>$('templates').click(),full=()=>all().every(c=>c.width>0)
  const close=async()=>{dialog.close();await wait(()=>all().every(c=>!c.width))}
  let enc=0,ready=0,closed=0,rejected=0
  const pending=[]
  HTMLCanvasElement.prototype.toBlob=function(fn,...args){return encoder.call(this,b=>{enc++;fn(b)},...args)}
  ImageBitmap.prototype.close=function(){closed++;return orig.call(this)}
  window.createImageBitmap=async blob=>{
   const bmp=await decode(blob)
   await new Promise(done=>pending.push(done))
   ready++
   return bmp
  }
  try{
   open();await wait(()=>full()&&enc===4)
   const before=all().map(e=>e.toDataURL())
   await close()
   open();await wait(()=>pending.length===4)
   await close()
   pending.splice(0).forEach(done=>done())
   await wait(()=>closed===4)
   if(!all().every(c=>!c.width))throw Error('late decode drew hidden thumbnails')
   open();await wait(()=>pending.length===4)
   await close()
   window.createImageBitmap=async()=>{rejected++;throw Error('synthetic decode failure')}
   open();await wait(full)
   pending.splice(0).forEach(done=>done())
   await wait(()=>closed===8)
   const after=all().map(e=>e.toDataURL())
   await close()
   return {ready,closed,rejected,match:before.every((s,i)=>s===after[i])}
  }finally{
   window.createImageBitmap=decode
   ImageBitmap.prototype.close=orig
   HTMLCanvasElement.prototype.toBlob=encoder
   pending.splice(0).forEach(done=>done())
  }
 })
 console.log("Decode races",cache)
 if(cache.ready!==8||cache.closed!==8||cache.rejected!==4||!cache.match)throw Error("stale gallery response")
}finally{await p.cdp('Emulation.clearDeviceMetricsOverride')}
