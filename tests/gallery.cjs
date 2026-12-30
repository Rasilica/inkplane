const {chromium,firefox,webkit}=require('playwright')
const {test}=require('node:test')
const assert=require('node:assert/strict')
const {pathToFileURL}=require('node:url')
for(const engine of [chromium,firefox,webkit])test(engine.name()+' templates and English',async()=>{
 const browser=await engine.launch()
 try{
  const page=await browser.newPage({offline:true,viewport:{width:1440,height:940}})
  const errors=[]
  page.on('pageerror',e=>errors.push(e.message))
  page.on('request',r=>{if(/^https?:/.test(r.url()))errors.push(r.url())})
  page.on('dialog',d=>d.accept())
  await page.goto(pathToFileURL('target/Inkplane.html').href+'?lang=en')
  assert.equal(await page.locator('html').getAttribute('lang'),'en')
  assert.equal(await page.innerText('#save'),'Save')
  const expected=await page.evaluate(()=>typeof CanvasRenderingContext2D.prototype.createConicGradient==='function'?14:12)
  const names=new Set()
  for(let i=0;i<expected;i++){
   await page.click('#templates')
   const cards=page.locator('#gallery button')
   assert.equal(await cards.count(),expected)
   if(!i&&engine===chromium)await page.screenshot({path:'target/gallery.png'})
   await cards.nth(i).click()
   names.add(await page.inputValue('#title'))
   assert.ok(await page.evaluate(()=>{
    const x=doc.layers[0].x
    return apply({move:[[0],1,0]},0)&&projectData().layers[0].x===x+1
   }))
   assert.doesNotMatch(await page.locator('body').innerText(),/[가-힣]/)
  }
  assert.equal(names.size,expected)
  assert.ok(names.has('Chroma'))
  assert.deepEqual(errors,[])
 }finally{await browser.close()}
})
