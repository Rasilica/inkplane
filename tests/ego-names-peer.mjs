// Prepend the current Ego task space t and a local QA page p.
const sourceUrl=await p.url()
if(!sourceUrl.includes('/inkplane/target/'))throw Error('local QA only')
const a=p, b=await t.newPage()
try{
 for(const page of [a,b]){
  await page.goto(sourceUrl)
  await page.snapshot()
  await page.evaluate(()=>{window.confirm=()=>true;$('parallel').checked=true})
 }
 const wait=(page,fn)=>page.waitForFunction(fn,undefined,{timeout:12000})
 await a.evaluate(()=>{
  if(!apply({open:{...blank(),layers:[newLayer('rect',10,20,150,80)]}},0))throw Error('setup')
  return signal(true)
 })
 for(const [from,to] of [[a,b],[b,a]]){
  await wait(from,()=>$('signalOut').value.length>10)
  await to.evaluate(code=>{$('signalIn').value=code;return signal(false)},await from.evaluate(()=>$('signalOut').value))
 }
 await wait(b,()=>!!shared)
 for(const page of [a,b])await page.evaluate(()=>choose(0))
 const ok=(x,label)=>{if(!x)throw Error(label)}
 await a.evaluate(()=>patch({name:'Volume'}))
 await wait(b,()=>pick()?.name==='Volume'&&$('layerName').value==='Volume')
 await b.snapshot()
 await b.fill('#layerName','Volume / Left')
 await a.evaluate(()=>patch({color:'#fa5511'}))
 await wait(b,()=>pick()?.color==='#fa5511')
 ok(await b.evaluate(()=>$('layerName').value==='Volume / Left'),'peer paint lost local name draft')
 await b.press('#layerName','Enter')
 await wait(a,()=>pick()?.name==='Volume / Left')
 await b.fill('#layerName','Draft')
 await a.evaluate(()=>patch({name:'Right'}))
 await wait(b,()=>pick()?.name==='Right')
 ok(await b.evaluate(()=>$('layerName').value==='Right'),'stale draft survived same-name update')
 await b.press('#layerName','Enter')
 await a.evaluate(()=>patch({name:null}))
 await wait(b,()=>!Object.hasOwn(pick(),'name')&&!$('layerName').value)
 for(const page of [a,b])await page.evaluate(()=>{
  const send=wire.send.bind(wire),queue=[]
  wire.send=data=>queue.push(()=>send(data))
  window.release=()=>queue.splice(0).forEach(f=>f())
 })
 await a.evaluate(()=>patch({name:'Left',style:{radius:12}}))
 await b.evaluate(()=>patch({color:'#0077ff'}))
 for(const page of [a,b])await page.evaluate(()=>release())
 await wait(b,()=>pick()?.name==='Left'&&pick().style.radius===12)
 await wait(a,()=>pick()?.color==='#0077ff')
 const read=page=>page.evaluate(()=>JSON.stringify(doc))
 ok(await read(a)===await read(b),'different docs')
 console.log('Two peers: draft survives color change, stale same-key canceled, clear, simultaneous edits')
}finally{
 for(const page of [a,b])await page.evaluate(()=>{leaveRoom();$('dirty').hidden=true})
 await b.close()
}
