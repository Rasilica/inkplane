const t=await useTaskSpace('Inkplane 58'),a=t.page('p1'),b=t.page('p2')
for(const p of [a,b]){
 if(!(await p.url()).includes('/inkplane/target/qa58'))throw Error('QA only')
 await p.reload()
 await p.evaluate(()=>{window.confirm=()=>true;window.alert=()=>{}})
}
await a.evaluate(()=>signal(true))
await a.waitForFunction(()=>$('signalOut').value.length>10)
const result=await b.evaluate(async offer=>{
 transaction=async()=>{throw Error('quota')}
 choose(0);patch({color:'#112233'})
 await flushBackup()
 $('signalIn').value=offer
 await signal(false)
 return {blocked:!peer,color:doc.layers[0].color,state:$('autosave').dataset.state}
},await a.evaluate(()=>$('signalOut').value))
console.log(result)
if(!result.blocked||result.color!=='#112233'||result.state!=='failed')throw Error('unsafe join')
