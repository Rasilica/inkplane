// Prepend a disposable local editor Page p from the current Ego task space.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const historyChecks=await p.evaluate(()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const inspect=cmd=>{
  const decode=TextDecoder.prototype.decode
  let bytes=0
  TextDecoder.prototype.decode=function(input,...args){bytes=Math.max(bytes,input.byteLength);return decode.call(this,input,...args)}
  try{check(apply(cmd,-1),cmd)}finally{TextDecoder.prototype.decode=decode}
  return bytes
 }
 const layers=Array.from({length:100000},(_,i)=>newLayer('rect',i%400*3,Math.floor(i/400)*3,8,8))
 check(apply({open:{...blank(),layers}},99999),'open')
 const first=doc.layers[0],last=doc.layers.at(-1),oldBytes=projectBytes()
 patch({color:'#10f4ad'})
 const edit=inspect('undo')
 check(edit>0&&edit<1024&&doc.layers[0]===first,'undo sent '+edit+' bytes for one layer')
 check(doc.layers.at(-1).color===last.color&&$('undo').disabled&&!$('redo').disabled,'undo state')
 const before=projectBytes()
 check(before.length===oldBytes.length&&before.every((b,i)=>b===oldBytes[i]),'stale byte cache')
 check(inspect('redo')<1024&&doc.layers.at(-1).color==='#10f4ad','redo color')
 check(apply({move:[[99999],-37,18]},-1),'move')
 const delta=inspect('undo')
 check(delta<200&&doc.layers[0]===first&&doc.layers.at(-1).x===last.x&&doc.layers.at(-1).y===last.y,'move undo')
 check(inspect('redo')<200&&doc.layers.at(-1).x===last.x-37&&doc.layers.at(-1).y===last.y+18,'move redo')
 check(!apply({move:[[99999],5000000,10]},-1),'reject out of range')
 check(inspect('undo')<200&&doc.layers.at(-1).x===last.x,'prior history intact')
 choose(99999);patch({color:'#225544'})
 check($('redo').disabled&&projectBytes()!==before,'branch')
 const untouched=doc.layers[1001]
 const ids=Array.from({length:65},(_,i)=>i)
 const appearance={appearance:{to:ids,color:'#385566',stroke:0,style:{radius:3}}}
 const batch=inspect(appearance)
 check(batch<20000&&doc.layers[1001]===untouched,'batch '+batch)
 check(inspect('undo')<20000&&doc.layers[0].color===first.color&&doc.layers[1001]===untouched,'sparse undo')
 check(inspect('redo')===batch&&doc.layers[64].color==='#385566','sparse redo')
 check(inspect({group:ids})<20000&&doc.layers[1].group,'group')
 check(inspect({ungroup:ids})<20000&&!doc.layers[1].group,'ungroup')
 check(inspect({swap:[0,2]})<1000&&inspect({visibility:2})<500,'swap and visibility')
 check(inspect({set:[1,{...doc.layers[1],link:['style','card']}]})<1024,'linked set')
 check(inspect({set:[4,{...doc.layers[4],link:['style','card']}]})<1024,'linked pair')
 check(inspect({set:[1,{...doc.layers[1],color:'#FFFF01'}]})<1024&&doc.layers[4].color==='#FFFF01','propagate')
 return {edit,delta,batch}
})
console.log('History transfer 100k',historyChecks)
const states=await p.evaluate(()=>{
 let checks=0
 const verify=()=>{
  const n=wasm.snapshot()
  const book=JSON.parse(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer,wasm.buffer(0),n)))
  if(book.active!==activeFrame||JSON.stringify(book.frames[activeFrame])!==JSON.stringify(doc))throw Error('state diverged at '+checks)
  checks++
  return JSON.stringify(doc)
 }
 const edit=cmd=>{
  if(!apply(cmd,-1))throw Error('failed '+JSON.stringify(cmd).slice(0,120))
  return verify()
 }
 const check=(ok,why)=>{if(!ok)throw Error(why)}
 const shape=i=>newLayer(i%2?'ellipse':'rect',i*8,4,22,27)
 const sweep=(edits,frame)=>{
  const saved=[edit({open:frame})]
  for(const op of edits)saved.push(edit(op))
  for(let i=edits.length-1;i>=0;i--)check(edit('undo')===saved[i],'wrong undo '+i)
  check($('undo').disabled,'undo past start')
  for(let i=1;i<=edits.length;i++)check(edit('redo')===saved[i],'wrong redo '+i)
  check($('redo').disabled,'redo past end')
 }
 const panel={...blank(),layers:Array.from({length:8},(_,i)=>shape(i))}
 sweep([{group:[0,2,5]},{move:[[2,0,5],7,11]},{visibility:2},{visibility:0},
  {swap:[1,3]},{visibility:4},{duplicate:[2,0,5]},{delete:[8,9,10]},{ungroup:[2,0,5]},
  {insert:[4,shape(0)]},{remove:1},{set:[0,{...shape(0),color:'#fde9ce'}]},
  {paper:[1120,690,'#223344']},{layout:{axis:'row',inner:'column',align:'center',gap:10,padding:8}},
  {set:[0,{...shape(0),w:80}]},{swap:[2,3]},{layout:null},{move:[[0,1],-3,5]}],panel)
 for(const count of [2,64,65,70]){
  const link=['style','Sync']
  const layers=Array.from({length:count},(_,i)=>({...shape(i),link,style:{opacity:40}}))
  sweep([{set:[0,{...layers[0],color:'#bb2266',style:{opacity:38,border:{color:'#dddddd',width:1,align:'inside',opacity:100}}}]}],{...blank(),layers})
 }
 edit({open:{version:2,active:0,frames:[panel,panel]}})
 const a=edit({move:[[2,5],10,8]})
 edit({frame:1});const b=edit({swap:[1,2]})
 edit({frame:0});edit('undo')
 check(edit({frame:1})===b&&$('redo').disabled,'frame history crossed')
 edit('undo');edit({frame:0})
 check(edit('redo')===a,'frame 0 redo')
 edit({frame:1});check(edit('redo')===b,'frame 1 redo')
 const trail=[edit({open:panel})]
 for(let n=0;n<112;n++){
  const i=n*7%8,j=(i+3)%8
  trail.push(edit([{swap:[i,j]},{move:[[i,j],1,-4]},{visibility:i},{set:[i,{...doc.layers[i],w:n+1}]}][n%4]))
 }
 for(let n=111;n>=12;n--)check(edit('undo')===trail[n],'deep undo')
 check($('undo').disabled,'history cap')
 for(let n=13;n<=112;n++)check(edit('redo')===trail[n],'deep redo')
 return checks
})
console.log('Editor equals Rust snapshot across history states',states)
