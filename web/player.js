let slide=0,gpu
function createGPU(){
 const surface=document.createElement('canvas')
 const gl=surface.getContext('webgl2',{alpha:false,antialias:false,preserveDrawingBuffer:true})
 if(!gl)return null
 const program=linkProgram(gl,`
 layout(location=0) in vec4 box;
 layout(location=1) in vec4 paint;
 uniform vec2 size;
 out vec2 uv;
 out vec4 ink;
 void main(){
  vec2 corner=vec2(gl_VertexID&1,gl_VertexID>>1);
  uv=corner*2.-1.;
  ink=paint;
  gl_Position=vec4((box.xy+corner*box.zw)/size*vec2(2.,-2.)+vec2(-1.,1.),0.,1.);
 }`,`
 precision highp float;
 in vec2 uv;
 in vec4 ink;
 out vec4 pixel;
 void main(){
  float r=length(uv);
  float edge=max(fwidth(r),0.00001);
  float alpha=ink.a>0.5?1.-smoothstep(1.-edge*.5,1.+edge*.5,r):1.;
  float opacity=1.-round(min(ink.a,1.-ink.a)*255.)*.01;
  pixel=vec4(ink.rgb,alpha*opacity);
 }`)
 if(!program)return null
 const buffer=gl.createBuffer()
 gl.bindBuffer(gl.ARRAY_BUFFER,buffer)
 gl.vertexAttribPointer(0,4,gl.FLOAT,false,20,0)
 gl.vertexAttribPointer(1,4,gl.UNSIGNED_BYTE,true,20,16)
 for(const i of [0,1]){gl.enableVertexAttribArray(i);gl.vertexAttribDivisor(i,1)}
 gl.enable(gl.BLEND)
 gl.blendFunc(gl.SRC_ALPHA,gl.ONE_MINUS_SRC_ALPHA)
 const size=gl.getUniformLocation(program,'size')
 surface.dataset.mode='gpu'
 surface.addEventListener('webglcontextlost',()=>{
  if(gpu?.surface===surface&&$('player').open)showSlide(slide,true)
  if(editGPU?.surface===surface){editGPU=null;painted=undefined;paint()}
 })
 return {surface,draw(frame,bytes){
  if(gl.isContextLost())return false
  gl.viewport(0,0,surface.width,surface.height)
  gl.uniform2f(size,frame.width,frame.height)
  gl.clearColor(...frame.background.slice(1).match(/../g).map(s=>parseInt(s,16)/255),1)
  gl.clear(gl.COLOR_BUFFER_BIT)
  gl.bufferData(gl.ARRAY_BUFFER,bytes,gl.DYNAMIC_DRAW)
  gl.drawArraysInstanced(gl.TRIANGLE_STRIP,0,4,bytes.length/20)
  return gl.getError()===gl.NO_ERROR
 },release(){
  gl.deleteBuffer(buffer)
  gl.deleteProgram(program)
  gl.getExtension("WEBGL_lose_context")?.loseContext()
  surface.width=surface.height=1
 }}
}
let stageSize
function showSlide(index,forceCanvas=false){
 if(index<0||index>=$('boards').length)return
 const width=Number($('previewWidth').value)
 const length=forceCanvas||width?-1:wasm.batch(index)
 let frame
 if(length>=0){
  // Instance data is followed by two little-endian dimensions and #RRGGBB.
  const ptr=wasm.buffer(0)+length
  const size=new DataView(wasm.memory.buffer,ptr,8)
  frame={width:size.getUint32(0,true),height:size.getUint32(4,true),background:new TextDecoder().decode(new Uint8Array(wasm.memory.buffer,ptr+8,7))}
 }else{
  const n=width?wasm.responsive(index,width,0,0,false):wasm.preview(index)
  if(n<0){
   $('previewWidth').value='0'
   return showSlide(index)
  }
  if(!n)return
  frame=JSON.parse(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer,wasm.buffer(0),n)))
 }
 const ratio=Math.min(1,1920/frame.width,1080/frame.height)
 const w=Math.max(1,Math.round(frame.width*ratio)),h=Math.max(1,Math.round(frame.height*ratio))
 let surface
 if(length>=0){
  gpu??=createGPU()
  if(gpu){
   gpu.surface.width=w
   gpu.surface.height=h
   if(gpu.draw(frame,new Uint8Array(wasm.memory.buffer,wasm.buffer(0),length)))surface=gpu.surface
  }
 }
 if(!surface){
  if(length>=0)return showSlide(index,true)
  surface=document.createElement('canvas')
  surface.dataset.mode='canvas'
  surface.width=w
  surface.height=h
  const c=surface.getContext('2d')
  c.scale(w/frame.width,h/frame.height)
  render(c,null,frame)
 }
 const screen=$('screen')
 const previous=screen.firstChild
 if(previous&&previous!==surface)previous.width=previous.height=1
 screen.replaceChildren(surface)
 const effect=$('transition').value
 surface.getAnimations().forEach(a=>a.cancel())
 if(previous&&effect!=='none'&&!matchMedia('(prefers-reduced-motion: reduce)').matches){
  surface.animate(effect==='slide'?[{transform:'translateX(100%)'},{transform:'none'}]:[{opacity:0},{opacity:1}],{duration:220,easing:'ease-out'})
 }
 slide=index
 stageSize=[frame.width,frame.height]
 $('pageNo').textContent=(slide+1)+' / '+$('boards').length
 $('prev').disabled=!slide
 $('next').disabled=slide+1===$('boards').length
}
$('screen').onclick=e=>{
 if(e.target.tagName!=='CANVAS')return
 const r=e.target.getBoundingClientRect()
 const x=(e.clientX-r.left)*stageSize[0]/r.width,y=(e.clientY-r.top)*stageSize[1]/r.height
 const width=Number($('previewWidth').value)
 const dest=width?wasm.responsive(slide,width,x,y,true):wasm.destination(slide,x,y)
 if(dest>=0)go(dest)
}
let trail=[],autoTimer
// Runs after every navigation: restarts the auto-next delay and stops it on the last frame.
function arm(){
 clearTimeout(autoTimer)
 $('back').disabled=!trail.length
 // A disabled button drops focus out of the dialog, which would silence the keys.
 if(document.activeElement?.disabled)$('screen').focus()
 if(slide+1>=$('boards').length)$('autoplay').value='0'
 const seconds=Number($('autoplay').value)
 if(seconds)autoTimer=setTimeout(()=>{if($('player').open)go(slide+1)},seconds*1000)
}
function go(index){
 const from=slide
 showSlide(index)
 if(slide!==from){
  if(trail.length===100)trail.shift()
  trail.push(from)
 }
 arm()
}
function back(){
 if(!trail.length)return
 showSlide(trail.pop())
 arm()
}
$('previewWidth').onchange=()=>showSlide(slide)
function resetPlayback(){
 $('previewWidth').value='0'
 clearTimeout(autoTimer)
 trail=[]
 $('autoplay').value='0'
}
$('play').onclick=()=>{
 if(draft.length||drag)return notice('진행 중인 편집을 먼저 마치세요.')
 pending++
 $('player').showModal()
 resetPlayback()
 showSlide(activeFrame)
 arm()
}
$('stop').onclick=()=>$('player').close()
$('player').onclose=()=>{
 if($('player').open)return
 resetPlayback()
 $('screen').replaceChildren()
 gpu?.release()
 gpu=null
}
$('prev').onclick=()=>go(slide-1)
$('next').onclick=()=>go(slide+1)
$('back').onclick=back
$('autoplay').onchange=arm
$('player').onkeydown=e=>{
 if(e.target.tagName==='SELECT'||e.altKey||e.ctrlKey||e.metaKey)return
 const target={ArrowRight:slide+1,ArrowLeft:slide-1,Home:0,End:$('boards').length-1}[e.key]
 if(target===undefined&&e.key!=='Backspace')return
 e.preventDefault()
 if(target===undefined)back()
 else go(target)
}

// Cache the raster between selections and pans. Exports always use render().
let editGPU,painted
// An unsupported frame skips GPU work. A failed context gets one more try per document.
const batchFailures=new WeakMap()
function releaseBatch(){
 const old=editGPU
 editGPU=painted=undefined
 old?.release()
 return false
}
function failBatch(attempts=(batchFailures.get(doc)??0)+1){
 batchFailures.set(doc,attempts)
 return releaseBatch()
}
function drawBatch(){ctx.drawImage(editGPU.surface,0,0,doc.width,doc.height)}
function paintBatch(present=true){
 if(doc.layers.length<2000)return releaseBatch()
 if(drag||batchFailures.get(doc)===2)return false
 const scale=zoom*(devicePixelRatio||1)
 const w=Math.ceil(doc.width*scale),h=Math.ceil(doc.height*scale)
 if(w>4096||h>4096||w*h>4194304)return false
 if(painted!==doc||editGPU.surface.width!==w||editGPU.surface.height!==h){
  painted=undefined
  const length=wasm.batch(activeFrame)
  if(length<0)return failBatch(2)
  editGPU??=createGPU()
  if(!editGPU)return failBatch()
  const {surface}=editGPU
  if(surface.width!==w)surface.width=w
  if(surface.height!==h)surface.height=h
  if(!editGPU.draw(doc,new Uint8Array(wasm.memory.buffer,wasm.buffer(0),length)))return failBatch()
  batchFailures.delete(doc)
  painted=doc
 }
 if(present)drawBatch()
 return true
}

function linkProgram(gl,vertex,fragment){
 const program=gl.createProgram()
 function shader(type,source){
  const s=gl.createShader(type)
  gl.shaderSource(s,'#version 300 es\n'+source)
  gl.compileShader(s)
  gl.attachShader(program,s)
  gl.deleteShader(s)
 }
 shader(gl.VERTEX_SHADER,vertex)
 shader(gl.FRAGMENT_SHADER,fragment)
 gl.linkProgram(program)
 if(!gl.getProgramParameter(program,gl.LINK_STATUS)){gl.deleteProgram(program);return null}
 gl.useProgram(program)
 return program
}
