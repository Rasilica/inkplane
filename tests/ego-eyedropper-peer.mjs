// Prepend the current Ego task space t and a local QA page p.
const sourceUrl=await p.url()
if(!sourceUrl.includes('/inkplane/target/'))throw Error('local QA only')
const a=p, b=await t.newPage()
try{
 for(const page of [a,b]){
  await page.goto(sourceUrl)
  await page.snapshot()
  await page.evaluate(()=>{window.confirm=()=>true;$('parallel').checked=false})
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
 await wait(b,()=>live()&&!writer&&doc.layers.length===1)
 await a.evaluate(()=>{choose(0);toggleSampler()})
 await wait(a,()=>tool==='eyedropper')
 await a.evaluate(()=>$('handoff').click())
 await wait(b,()=>writer)
 const state=page=>page.evaluate(()=>[writer,tool,$('sampleColor').disabled,document.querySelector('main').inert])
 const first=await state(a),second=await state(b)
 console.log('handoff',JSON.stringify({first,second}))
 if(first.join()!=='false,select,true,true'||second.join()!=='true,select,false,false')throw Error('stale sampler role')
 await b.evaluate(()=>{choose(0);toggleSampler();const r=canvas.getBoundingClientRect();commitSample({clientX:r.left+ox+180*zoom,clientY:r.top+oy+100*zoom})})
 await wait(a,()=>doc.layers[0].color.toLowerCase()===doc.background.toLowerCase())
 await b.evaluate(()=>$('handoff').click())
 await wait(a,()=>writer&&!$('sampleColor').disabled)
 console.log('Returned and synced')
}finally{
 for(const page of [a,b])await page.evaluate(()=>{leaveRoom();$('dirty').hidden=true})
 await b.close()
}
