const t=await useTaskSpace('Inkplane 43-46'),a=t.page('p1'),b=t.page('p2')
for(const p of [a,b]){
 if(!(await p.url()).includes('/inkplane/target/qa46'))throw Error('QA only')
 await p.reload()
 await p.evaluate(()=>{window.confirm=()=>true;$('parallel').checked=true})
}
async function join(){
 await a.evaluate(()=>signal(true))
 for(const [from,to] of [[a,b],[b,a]]){
  await from.waitForFunction(()=>$('signalOut').value.length>10,undefined,{timeout:5000})
  await to.evaluate(code=>{$('signalIn').value=code;return signal(false)},await from.evaluate(()=>$('signalOut').value))
 }
 await b.waitForFunction(()=>!!shared,undefined,{timeout:5000})
}
await a.evaluate(()=>{
 const layer={kind:'rect',x:2,y:2,w:8,h:8,color:'#113355'}
 if(!apply({open:{...blank(),layers:[layer,{...layer,x:77}]}},-1))throw Error('setup')
})
await join()
await a.evaluate(()=>{
 const pc=peer
 Object.defineProperty(pc,'connectionState',{value:'disconnected',configurable:true})
 pc.onconnectionstatechange()
 if(!pc.recoveryTimer)throw Error('no recovery timer')
 delete pc.connectionState
 pc.onconnectionstatechange()
 if(pc.recoveryTimer||!live())throw Error('temporary disconnect')
 Object.defineProperty(pc,'connectionState',{value:'disconnected',configurable:true})
 pc.onconnectionstatechange()
})
for(const p of [a,b])await p.waitForFunction(()=>!peer&&!shared&&!document.querySelector('main').inert,undefined,{timeout:16000})
await a.evaluate(()=>{choose(0);patch({color:'#008877'})})
const original=await b.evaluate(()=>{
 choose(0);patch({color:'#778899',x:321})
 return documentId
})
await join()
await b.waitForFunction(()=>doc.layers[0].color==='#008877',undefined,{timeout:3000})
for(const p of [a,b])await p.waitForFunction(()=>doc.layers[0].x===321&&doc.layers[0].color==='#008877',undefined,{timeout:3000})
const saved=await b.evaluate(async id=>{
 let req
 await transaction('readonly',s=>{req=s.index('documentId').openCursor(id,'prev')})
 return JSON.parse(new TextDecoder().decode(req.result.value.bytes)).layers[0].color
},original)
if(saved!=='#778899')throw Error('missing offline guest backup')
async function disconnect(p){
 await p.evaluate(()=>wire.close())
 for(const tab of [a,b])await tab.waitForFunction(()=>!peer&&!shared,undefined,{timeout:5000})
}
async function compare(x,color){
 for(const p of [a,b])await p.waitForFunction(([x,c])=>shared&&doc.layers[0].x===x&&doc.layers[0].color===c,[x,color],{timeout:5000})
 const docs=await Promise.all([a,b].map(p=>p.evaluate(()=>JSON.stringify(doc))))
 if(docs[0]!==docs[1])throw Error('rejoin diverged')
}
for(let i=1;i<=3;i++){
 await disconnect(i%2?b:a)
 const color='#12345'+i
 await a.evaluate(color=>{choose(0);patch({color})},color)
 await b.evaluate(x=>{choose(0);patch({x,color:'#999999'})},321+i)
 await join()
 await compare(321+i,color)
}
console.log('repeated rejoin OK')
await disconnect(a)
await b.evaluate(()=>{
 choose(0);patch({x:555})
 window.prompts=0
 window.confirm=()=>++window.prompts===1
})
await join()
await compare(324,'#123453')
if(await b.evaluate(()=>window.prompts)!==2)throw Error('missing merge prompt')
await disconnect(b)
await a.evaluate(()=>{
 choose(0);remove()
 if(!apply({insert:[1,{kind:'rect',x:11,y:2,w:8,h:8,color:'#112233'}]},1))throw Error('replacement')
})
await b.evaluate(()=>{window.prompts=0;window.confirm=()=>{window.prompts++;return true};choose(0);patch({x:666})})
await join()
await compare(77,'#113355')
if(await b.evaluate(()=>window.prompts)!==1)throw Error('unsafe merge offered')
await disconnect(a)
console.log('timeout, backup, declined merge and same-count replacement OK')
// Simulate a queued change that never reaches the host before channel closure.
await join()
const interrupted=await b.evaluate(()=>{
 wire.send=()=>{}
 choose(0);patch({x:456})
 return documentId
})
await disconnect(b)
if(await a.evaluate(()=>doc.layers[0].x)!==77)throw Error('drop simulation failed')
await join()
await compare(456,'#113355')
const backupX=await b.evaluate(async id=>{
 let req
 await transaction('readonly',s=>{req=s.index('documentId').openCursor(id,'prev')})
 return JSON.parse(new TextDecoder().decode(req.result.value.bytes)).layers[0].x
},interrupted)
if(backupX!==456)throw Error('undelivered change missing from backup')
await disconnect(a)
console.log('undelivered edit preserved in guest backup')
await join()
await b.evaluate(()=>{choose(0);patch({x:460})})
await a.waitForFunction(()=>doc.layers[0].x===460)
await b.waitForFunction(()=>shared.pending.length===0)
await a.evaluate(()=>{wire.send=()=>{}})
await b.evaluate(()=>patch({x:470}))
await a.waitForFunction(()=>doc.layers[0].x===470)
await b.evaluate(()=>{
 if(shared.pending.length!==1)throw Error('expected lost acknowledgement')
 wire.send=()=>{}
 patch({x:480,color:'#333333',style:{shadow:12}})
 patch({x:490})
})
await disconnect(b)
await a.evaluate(()=>{choose(0);patch({color:'#abcdef'})})
await join()
await compare(490,'#abcdef')
if(!await a.evaluate(()=>doc.layers[0].style.shadow===12))throw Error('missing style')
await b.waitForFunction(()=>shared.pending.length===0)
await disconnect(a)
console.log('ack, partial delivery, host conflict and guest style OK')
