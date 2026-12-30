// Use two disposable Inkplane test tabs, never an open user document.
const task=await useTaskSpace('Inkplane 35-41')
const a=task.page('p1'),b=task.page('p2')
for(const page of [a,b]){
 if(!(await page.url()).includes('/inkplane/target/qa41'))throw Error('expected QA copy')
 await page.evaluate(()=>{
  window.confirm=()=>true
  $('parallel').checked=true
 })
}
const wait=(p,fn)=>p.waitForFunction(fn,undefined,{timeout:5000})
await a.evaluate(()=>{
 const l={kind:'rect',x:2,y:2,w:8,h:8,color:'#113355',text:'서울🌐'.repeat(40)}
 if(!apply({open:{...blank(),layers:Array(1200).fill(l)}},-1))throw Error('setup')
 return signal(true)
})
for(const [from,to] of [[a,b],[b,a]]){
 await wait(from,()=>$('signalOut').value.length>10)
 await to.evaluate(code=>{$('signalIn').value=code;return signal(false)},await from.evaluate(()=>$('signalOut').value))
}
await wait(b,()=>!!shared)
if(!await b.evaluate(()=>doc.layers.length===1200&&doc.layers.at(-1).text==='서울🌐'.repeat(40)))throw Error('large sync')
await a.evaluate(()=>{choose(0);patch({style:{radius:4,glass:glassPresets.clear}})})
await wait(b,()=>doc.layers[0]?.style?.glass?.refraction===40&&doc.layers[0].style.radius===4)
await b.evaluate(()=>{choose(0);styleChange('glass',{...pick().style.glass,tint:36})})
await wait(a,()=>doc.layers[0].style.glass.tint===36)
await a.evaluate(()=>patch({style:{blend:'multiply',gradient:{kind:'linear',angle:51,end:'#112233',stops:[{at:49,color:'#2255dd'}]}}}))
await wait(b,()=>doc.layers[0].style.gradient?.stops?.[0].at===49&&doc.layers[0].style.blend==='multiply')
await b.evaluate(()=>styleChange('gradient',{...pick().style.gradient,angle:112}))
await wait(a,()=>doc.layers[0].style.gradient.angle===112)
await a.evaluate(()=>patch({style:{}}))
await wait(b,()=>!doc.layers[0].style.glass&&!doc.layers[0].style.radius&&!doc.layers[0].style.blend&&!doc.layers[0].style.gradient)
for(const p of [a,b])await p.evaluate(()=>{
 const send=wire.send.bind(wire)
 const queue=[]
 wire.send=data=>queue.push(()=>send(data))
 window.release=()=>queue.splice(0).forEach(f=>f())
 choose(0)
})
await a.evaluate(()=>patch({color:'#112233',style:{shadow:16}}))
await b.evaluate(()=>patch({x:234,style:{opacity:55}}))
for(const p of [a,b])await p.evaluate(()=>release())
await wait(b,()=>doc.layers[0].color==='#112233')
const read=p=>p.evaluate(()=>{const l=doc.layers[0];return [l.x,l.color,l.style.shadow,l.style.opacity]})
const values=await Promise.all([read(a),read(b)])
console.log(values)
await a.evaluate(()=>patch({color:'#abcdef'}))
await b.evaluate(()=>patch({color:'#ffaa00'}))
for(const p of [a,b])await p.evaluate(()=>release())
await wait(b,()=>doc.layers[0].color==='#abcdef')
await a.evaluate(()=>{if(!apply({visibility:2},-1))throw Error('visibility blocked')})
await b.evaluate(()=>{choose(2);patch({x:81})})
for(const p of [a,b])await p.evaluate(()=>release())
for(const p of [a,b])await wait(p,()=>doc.layers[2].hidden&&doc.layers[2].x===81)
const count=await a.evaluate(()=>doc.layers.length)
for(const [p,color] of [[a,'#111111'],[b,'#222222']]){
 await p.evaluate(color=>{
  const n=doc.layers.length
  if(!apply({insert:[n,{kind:'rect',x:0,y:0,w:10,h:10,color}]},n))throw Error('insert')
 },color)
}
for(const p of [a,b])await p.evaluate(()=>release())
for(const p of [a,b])await p.waitForFunction(n=>doc.layers.length===n+2,count,{timeout:3000})
await a.evaluate(()=>{choose(0);remove()})
await b.evaluate(()=>{choose(0);patch({x:56});choose(1);patch({x:78})})
for(const p of [a,b])await p.evaluate(()=>release())
for(const p of [a,b])await p.waitForFunction(n=>doc.layers.length===n+1&&doc.layers[0].x===78,count,{timeout:3000})
const states=await Promise.all([a,b].map(p=>p.evaluate(()=>JSON.stringify(doc))))
if(states[0]!==states[1])throw Error('diverged')
await a.evaluate(()=>{choose(0);presence([42,67]);release()})
await wait(b,()=>shared.remote?.point?.[0]===42&&shared.remote.ids.includes(shared.ids[0]))
console.log('concurrent inserts, delete/edit, cursor and selection OK')
await a.evaluate(()=>leaveRoom())
await wait(b,()=>!shared)
for(const p of [a,b])await p.evaluate(()=>apply({open:example()},-1))
if(values.some(v=>JSON.stringify(v)!==JSON.stringify([234,'#112233',16,55])))throw Error('lost property')
