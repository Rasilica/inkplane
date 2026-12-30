// Two disposable local pages, no external signaling service.
const url=await p.url()
if(!url.includes('/inkplane/target/'))throw Error('local QA only')
const other=await t.newPage()
try{
 for(const page of [p,other]){
  await page.goto(url)
  await page.evaluate(()=>{window.confirm=()=>true;$('parallel').checked=true})
 }
 const wait=(page,fn)=>page.waitForFunction(fn,undefined,{timeout:9000})
 await p.evaluate(()=>{
  if(!$('sessionLog'))throw Error('missing session log')
  if(!apply({open:{...blank(),layers:[newLayer('rect',10,10,50,50)]}},0))throw Error('setup')
  return signal(true)
 })
 for(const [a,b] of [[p,other],[other,p]]){
  await wait(a,()=>$('signalOut').value.length>10)
  await b.evaluate(value=>{$('signalIn').value=value;return signal(false)},await a.evaluate(()=>$('signalOut').value))
 }
 await wait(other,()=>!!shared)
 await p.evaluate(()=>{choose(0);patch({name:'Private test label',color:'#123456'})})
 await wait(other,()=>doc.layers[0].color==='#123456')
 await other.evaluate(()=>{choose(0);patch({style:{mask:'hexagon'}})})
 await wait(p,()=>doc.layers[0].style?.mask==='hexagon')
 for(const page of [p,other]){
  const result=await page.evaluate(()=>{
   $('collab').click()
   const log=$('sessionLog')
   if(log.children.length!==2||log.textContent.includes('Private')||log.textContent.includes('#123456'))throw Error('session data')
   const authors=[...log.children].map(e=>e.dataset.author)
   choose(-1)
   log.querySelector('button').click()
   if(single()!==0||$('room').open)throw Error('jump')
   return authors.join()
  })
  if(result!==(page===p?'peer,self':'self,peer'))throw Error(result)
 }
 await p.evaluate(()=>{
  $('collab').click()
  if($('revertMine').disabled)throw Error('untouched fields should revert')
  $('revertMine').click()
 })
 await wait(other,()=>!doc.layers[0].name&&doc.layers[0].color!=='#123456')
 for(const page of [p,other])await page.evaluate(()=>{
  if(doc.layers[0].style.mask!=='hexagon')throw Error('lost peer mask')
 })
 await p.evaluate(()=>{choose(0);patch({color:'#998877'})})
 await wait(other,()=>doc.layers[0].color==='#998877')
 await other.evaluate(()=>{choose(0);patch({color:'#001122'})})
 await wait(p,()=>doc.layers[0].color==='#001122')
 await p.evaluate(()=>{
  $('collab').click()
  if(!$('revertMine').disabled)throw Error('stale reversal')
  room.close()
 })
 await p.evaluate(()=>{for(let i=1;i<=36;i++)patch({x:i+20})})
 await wait(other,()=>doc.layers[0].x===56)
 await other.evaluate(()=>{
  $('collab').click()
  if($('sessionLog').children.length!==32)throw Error('limit')
  leaveRoom()
  if($('sessionLog').children.length)throw Error('cleanup')
 })
 await wait(p,()=>!shared&&!$('sessionLog').children.length)
 console.log('two peers, jump, 32-entry limit, cleanup')
}finally{
 for(const page of [p,other])await page.evaluate(()=>{leaveRoom();$('dirty').hidden=true})
 await other.close()
}
