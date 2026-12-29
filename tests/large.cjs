const {chromium,firefox,webkit}=require('playwright')
const {test}=require('node:test')
const assert=require('node:assert/strict')
const {pathToFileURL}=require('node:url')
const {execFileSync}=require('node:child_process')
const file=process.env.BENCH_FILE||'target/Inkplane.html'
for(const engine of [chromium,firefox,webkit])test(engine.name()+' 1000 layers',async()=>{
 const browser=await engine.launch()
 try{
  const page=await browser.newPage({offline:true})
  page.setDefaultTimeout(5000)
  await page.goto(pathToFileURL(file).href)
  await page.waitForSelector('.layer')
  await page.evaluate(()=>{
   const layers=Array.from({length:1000},(_,i)=>({kind:'rect',x:i%40*30,y:Math.floor(i/40)*30,w:24,h:24,color:'#335577',text:'',bold:false,stroke:0}))
   if(!apply({open:{...blank(),layers}},999))throw Error('open')
  })
  if(engine===chromium){
   const metrics=await page.evaluate(()=>{
    const edits=[],draws=[]
    for(let i=0;i<30;i++){
     const start=performance.now()
     patch({color:i%2?'#aa2200':'#aa3300'})
     void document.querySelector('#layers').offsetHeight
     const end=performance.now()
     paint()
     edits.push(end-start)
     draws.push(performance.now()-end)
    }
    const median=a=>a.slice(5).sort((a,b)=>a-b)[12]
    return {editMs:median(edits),paintMs:median(draws),rows:document.querySelectorAll('.layer').length}
   })
   const session=await page.context().newCDPSession(page)
   await session.send('HeapProfiler.collectGarbage')
   const {usedSize}=await session.send('Runtime.getHeapUsage')
   const host=await browser.newBrowserCDPSession()
   const {processInfo}=await host.send('SystemInfo.getProcessInfo')
   const rss=process.platform==="win32"?[]:processInfo.filter(p=>p.type==='renderer').map(p=>Number(execFileSync('ps',['-o','rss=','-p',String(p.id)])))
   console.log({version:browser.version(),...metrics,heapKiB:Math.round(usedSize/1024),rendererKiB:rss})
   assert.equal(await page.evaluate(()=>doc.layers[999].color),'#aa2200')
  }
  if(process.env.BENCH_FILE)return
  assert.ok(await page.locator('.layer').count()<=50)
  assert.equal(await page.locator('.layer').first().innerText(),'사각형 1000')
  if(engine===chromium){
   await page.locator('.layer button').first().focus()
   for(let i=0;i<50;i++)await page.keyboard.press('Tab')
   assert.equal(await page.evaluate(()=>document.activeElement.textContent),'사각형 975')
  }
  await page.evaluate(()=>document.querySelector('#layers').scrollTop=40000)
  const bottom=page.locator('.layer').filter({hasText:/사각형 1$/})
  await bottom.locator('button').first().click()
  assert.equal(await page.evaluate(()=>single()),0)
  await bottom.locator('button').last().click()
  assert.deepEqual(await page.evaluate(()=>doc.layers.flatMap((l,i)=>l.hidden?[i]:[])),[0])
  await page.click('#undo')
  assert.ok(await page.evaluate(()=>!doc.layers[0].hidden))
  await page.evaluate(()=>choose(999))
  await page.waitForSelector('.layer.active')
  assert.equal(await page.locator('.layer.active').innerText(),'사각형 1000')
 }finally{await browser.close()}
})
