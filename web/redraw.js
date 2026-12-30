// Finds the one canvas rectangle that a small edit of a large rect/ellipse document touches.
const [resetRedraw,redrawRegion]=(()=>{
 // Handles, outlines and antialiasing reach past the shape, in CSS pixels.
 const PAD=8,MAX_CHANGED=64
 let last=null,extent=0
 const reset=()=>{last=null}
 const simple=l=>{
  const s=l.style
  extent=Math.max(extent,Math.max(l.w,l.h)+2*borderOut(s?.border))
  return (l.kind==='rect'||l.kind==='ellipse')&&!(s&&(s.glass||s.innerShadow||s.rotation||s.shadow||s.blur))
 }
 const box=(l,dx=0,dy=0)=>{
  const out=borderOut(l.style?.border)
  return [l.x+dx-out,l.y+dy-out,l.x+l.w+dx+out,l.y+l.h+dy+out]
 }
 // Indices that differ from the previous document, or null when only a full paint is safe.
 function changes(before){
  const layers=doc.layers
  if(!before)return layers.every(simple)?[]:null
  if(before===doc)return []
  if(before.layers.length!==layers.length||before.width!==doc.width||before.height!==doc.height||before.background!==doc.background)return null
  const ids=[]
  for(let i=0;i<layers.length;i++){
   if(layers[i]===before.layers[i])continue
   // Unchanged references passed this test on an earlier call.
   if(ids.length===MAX_CHANGED||!simple(layers[i]))return null
   ids.push(i)
  }
  return ids
 }
 function region(accelerated){
  const moving=drag?.moving&&selection.size===1&&!Number.isFinite(drag.gx)&&!Number.isFinite(drag.gy)
  if(accelerated||doc.layers.length<10000||selection.size>1||drag&&!moving||shared||editing||tool==='eyedropper'||draft.length||rampActive()){
   reset()
   return null
  }
  const ratio=canvasDensity
  const view=[canvas.width,canvas.height,ox,oy,zoom,ratio].join()
  const prev=last?.view===view?last:null
  if(!prev)extent=0
  const ids=changes(prev?.doc)
  if(!ids){
   reset()
   return null
  }
  const selected=pick()
  const dx=moving?drag.dx:0,dy=moving?drag.dy:0
  const current=selected&&box(selected,dx,dy)
  last={doc,view,box:current}
  if(!prev)return null
  const boxes=[prev.box,current].filter(Boolean)
  for(const i of ids)boxes.push(box(prev.doc.layers[i]),box(doc.layers[i]))
  if(!boxes.length)return null
  let x0=Infinity,y0=Infinity,x1=-Infinity,y1=-Infinity
  for(const [a,b,c,d] of boxes){
   x0=Math.min(x0,a);y0=Math.min(y0,b)
   x1=Math.max(x1,c);y1=Math.max(y1,d)
  }
  const left=Math.min(canvas.width,Math.max(0,Math.floor((ox+x0*zoom-PAD)*ratio)))
  const top=Math.min(canvas.height,Math.max(0,Math.floor((oy+y0*zoom-PAD)*ratio)))
  const right=Math.max(left,Math.min(canvas.width,Math.ceil((ox+x1*zoom+PAD)*ratio)))
  const bottom=Math.max(top,Math.min(canvas.height,Math.ceil((oy+y1*zoom+PAD)*ratio)))
  if(right<=left||bottom<=top)return {empty:true}
  // Rasterizing a clipped curve can change edge pixels, even away from the edit.
  // Keep every shape touching the edit inside the clip and restore the untouched rim.
  const pad=Math.ceil(extent*zoom*ratio)+2
  const area={left:Math.max(0,left-pad),top:Math.max(0,top-pad),
   right:Math.min(canvas.width,right+pad),bottom:Math.min(canvas.height,bottom+pad)}
  const w=area.right-area.left,h=area.bottom-area.top
  if(w>512||h>512||w*h>canvas.width*canvas.height/2)return null
  return {...area,inner:[left,top,right-left,bottom-top]}
 }
 return [reset,region]
})()

function repaintRegion(area){
 const {left,top,right,bottom,inner}=area,w=right-left,h=bottom-top
 const scratch=scratch2D(w,h,true)
 scratch.drawImage(canvas,left,top,w,h,0,0,w,h)
 ctx.save()
 ctx.setTransform(1,0,0,1,0,0)
 ctx.beginPath()
 ctx.rect(left,top,w,h)
 ctx.clip()
 paintFrame(false,area)
 ctx.setTransform(1,0,0,1,0,0)
 ctx.beginPath()
 ctx.rect(left,top,w,h)
 ctx.rect(...inner)
 ctx.clip('evenodd')
 ctx.clearRect(left,top,w,h)
 ctx.drawImage(scratch.canvas,0,0,w,h,left,top,w,h)
 ctx.restore()
}
