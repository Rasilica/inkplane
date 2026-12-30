if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
console.log(await p.evaluate(async()=>{
 const frame=templates.find(([name])=>name==='Glass Lab')[1]()
 if(!apply({open:frame},[]))throw Error('open')
 const api=HTMLCanvasElement.prototype,encode=api.toBlob,old=download,ask=window.confirm
 const retained=[]
 try{
  api.toBlob=function(done,...args){
   return encode.call(this,blob=>{
    if(this.height===frame.height)retained.push(this.width*this.height*4)
    done(blob)
   },...args)
  }
  const png=await new Promise(resolve=>{download=resolve;exportPng()})
  const bitmap=await createImageBitmap(png)
  if(bitmap.width!==frame.width||bitmap.height!==frame.height)throw Error('PNG dimensions')
  bitmap.close()
  window.confirm=()=>true
  let svg
  download=blob=>svg=blob
  await $('svgOut').onclick()
  if(!svg||retained.length!==2||retained.some(Boolean))throw Error('canvas bytes at callback '+retained)
  return {retained}
 }finally{api.toBlob=encode;download=old;window.confirm=ask}
}))
