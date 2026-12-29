const task=await useTaskSpace('Inkplane 55'),p=task.page('p1')
const fs=await import('node:fs/promises')
const url=new URL(await p.url())
if(url.protocol!=='file:'||!url.pathname.endsWith('/target/qa55.html'))throw Error('QA only')
const bytes=await fs.readFile(new URL('Coral.wasm',url))
console.log(await p.evaluate(async bytes=>{
 const run=data=>wasmPlugin(new File([new Uint8Array(data)],'Coral.wasm'))
 const valid=await run(bytes)
 if(valid.set.color!=='#ff654c')throw Error('wrong output')
 const prefix=[0,97,115,109,1,0,0,0,1,5,1,96,0,1,127]
 const imported=[...prefix,2,7,1,1,97,1,98,0,0]
 const infinite=[...prefix,3,2,1,0,7,9,1,5,99,111,108,111,114,0,0,10,11,1,9,0,3,64,12,0,11,65,0,11]
 const extra=[...prefix,3,2,1,0,7,13,2,5,99,111,108,111,114,0,0,1,120,0,0,10,6,1,4,0,65,1,11]
 for(const bad of [extra,imported,infinite]){
  if(!WebAssembly.validate(new Uint8Array(bad)))throw Error('bad fixture')
  if(await run(bad).then(()=>true,()=>false))throw Error('unsafe')
 }
 return valid
},Array.from(bytes)))
