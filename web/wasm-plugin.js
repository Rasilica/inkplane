// Only the RGB result survives installation. Never pass the project to plugin code.
async function wasmPlugin(file){
 if(file.size>65536)throw Error()
 const bytes=await file.arrayBuffer()
 function evaluateColor({data}){
  try{
   const b=new Uint8Array(data)
   // This SDK permits one bounded 32-bit memory, no imports, tables or start function.
   for(let i=8;i<b.length;){
    const type=b[i++]
    if(![0,1,3,5,6,7,10,11,12].includes(type))throw Error()
    let size=0,shift=0
    do{
     if(i>=b.length||shift>14)throw Error()
     size+=(b[i]&127)<<shift
     shift+=7
    }while(b[i++]&128)
    if(type===5&&(size!==4||b[i]!==1||b[i+1]!==1||b[i+3]>32))throw Error()
    i+=size
   }
   const mod=new WebAssembly.Module(data)
   if(WebAssembly.Module.exports(mod).some(e=>!(e.kind==='function'&&e.name==='color'||e.kind==='memory'&&e.name==='memory')))throw Error()
   const {color}=new WebAssembly.Instance(mod).exports
   if(typeof color!=='function'||color.length!==0)throw Error()
   const rgb=color()
   postMessage(Number.isInteger(rgb)&&rgb>=0&&rgb<=0xffffff?rgb:null)
  }catch{postMessage(null)}
 }
 const url=URL.createObjectURL(new Blob(['onmessage='+evaluateColor.toString()],{type:'text/javascript'}))
 let worker,timer
 try{
  worker=new Worker(url)
  const rgb=await new Promise((resolve,reject)=>{
   timer=setTimeout(()=>reject(Error('Timeout')),1000)
   worker.onerror=reject
   worker.onmessage=e=>e.data===null?reject(Error('Invalid WASM')):resolve(e.data)
   worker.postMessage(bytes,[bytes])
  })
  return createPlugin(file.name.slice(0,-5),{color:'#'+rgb.toString(16).padStart(6,'0')})
 }finally{
  clearTimeout(timer)
  worker?.terminate()
  URL.revokeObjectURL(url)
 }
}
