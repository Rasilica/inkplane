const {chromium,firefox,webkit}=require('playwright')
const {test}=require('node:test')
const assert=require('node:assert/strict')
const {pathToFileURL}=require('node:url')
const fs=require('node:fs')
const svg='<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="800">'+Array.from({length:1000},(_,i)=>`<rect x="${i%40*30}" y="${Math.floor(i/40)*30}" width="24" height="24" fill="#335577"/>`).join('')+'</svg>'
fs.writeFileSync('target/grid-1000.svg',svg)
for(const engine of [chromium,firefox,webkit])test(engine.name()+' scale',async()=>{
 const browser=await engine.launch()
 try{
  const page=await browser.newPage({offline:true})
  page.setDefaultTimeout(8000)
  page.on('dialog',d=>d.accept())
  await page.goto(pathToFileURL('target/Inkplane.html').href)
  const metrics=await page.evaluate(svg=>{
   const start=performance.now()
   replaceDocument(parseSvg(svg),'Grid')
   choose(999)
   const open=performance.now()-start,times=[]
   for(let i=0;i<30;i++){
    const t=performance.now()
    patch({color:i%2?'#aa2200':'#335577'})
    void layerList.offsetHeight
    if(i>=5)times.push(performance.now()-t)
   }
   return {open,edit:times.sort((a,b)=>a-b)[12],count:doc.layers.length}
  },svg)
  assert.equal(metrics.count,1000)
  if(engine===chromium&&process.platform==='darwin'){
   const session=await browser.newBrowserCDPSession()
   const {processInfo}=await session.send('SystemInfo.getProcessInfo')
   metrics.rssKiB=processInfo.filter(p=>p.type==='renderer').map(p=>Number(require('node:child_process').execFileSync('ps',['-o','rss=','-p',String(p.id)])))
  }
  console.log(metrics)
  const layer={kind:'rect',x:0,y:0,w:8,h:8,color:'#335577',text:'',bold:false,stroke:0}
  const layers=Array.from({length:10000},(_,i)=>({...layer,x:10*(i%100),y:10*Math.floor(i/100)}))
  const load=layers=>page.setInputFiles('#file',{name:'large.json',mimeType:'application/json',buffer:Buffer.from(JSON.stringify({version:1,width:1000,height:1000,background:'#ffffff',layers}))})
  await load(layers)
  await page.waitForFunction(()=>doc.layers.length===10000)
  assert.ok(await page.locator('.layer').count()<50)
  const result=await page.evaluate(()=>{
   const pixel=()=>[...ctx.getImageData(Math.floor(ox+4*zoom),Math.floor(oy+4*zoom),1,1).data]
   const initial=pixel(),mode=canvas.dataset.mode
   choose(0)
   patch({color:'#ff1100'})
   choose(-1); const changed=pixel()
   choose(doc.layers.map((_,i)=>i))
   apply({move:[[...selection],1,0]})
   const moved=doc.layers.every((l,i)=>l.x===i%100*10+1)
   apply('undo',-1)
   const previous=doc.layers[9999]
   apply({move:[[0],1,0]},-1)
   const shared=doc.layers[9999]===previous
   apply('undo',-1)
   return {initial,mode,changed,moved,shared,x:doc.layers[0].x}
  })
  console.log(result)
  assert.deepEqual(result.initial,[51,85,119,255])
  assert.deepEqual(result.changed,[255,17,0,255])
  assert.ok(result.shared)
  assert.ok(result.moved&&result.x===0)
  if(engine===chromium)assert.equal(result.mode,'gpu')
  assert.equal(await page.evaluate(()=>{
   editGPU?.release()
   editGPU=null
   painted=undefined
   paint()
   return canvas.dataset.mode
  }),'canvas')
  const save=page.waitForEvent('download')
  await page.click('#save')
  const saved=JSON.parse(fs.readFileSync(await (await save).path()))
  assert.equal(saved.layers.length,10000)
  assert.equal(saved.layers[0].color,'#ff1100')
  await page.click('#new')
  await load(saved.layers)
  await page.waitForFunction(()=>doc.layers.length===10000)
  await load([...layers,layer])
  await page.waitForSelector('#notice:not([hidden])')
  assert.equal(await page.evaluate(()=>doc.layers[0].color),'#ff1100')
 }finally{await browser.close()}
})
