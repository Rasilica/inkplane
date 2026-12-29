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
await join()
await b.waitForFunction(()=>doc.layers[0].color==='#008877',undefined,{timeout:3000})
await a.evaluate(()=>leaveRoom())
console.log('temporary disconnect, offline edit, new invite OK')
