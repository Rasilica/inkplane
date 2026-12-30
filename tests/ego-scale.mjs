// Run via ego-browser nodejs with Inkplane open in the QA task space.
const task=await useTaskSpace('Inkplane 32-34')
const p=task.page('p1')
const result=await p.evaluate(()=>{
 const layers=Array.from({length:10000},(_,i)=>({kind:'rect',x:i%100*10,y:Math.floor(i/100)*10,w:8,h:8,color:'#335577',text:'',bold:false,stroke:0}))
 if(!apply({open:{...blank(),layers}},9999))throw Error('open')
 const surface=document.createElement('canvas')
 surface.width=surface.height=32
 const c=surface.getContext('2d'),save=c.save.bind(c)
 let saves=0
 c.save=()=>{saves++;save()}
 render(c,{moving:true,dx:3,dy:2})
 if(saves>3)throw Error('per-layer canvas saves: '+saves)
 const layer=layers[0]
 render(c,null,{...blank(),layers:[layer,{...layer,x:10,hidden:true},
  {...layer,y:10,stroke:1},{...layer,x:10,y:10,style:{opacity:0}}]})
 const pixel=(x,y)=>[...c.getImageData(x,y,1,1).data].join(',')
 if(pixel(4,4)!=='51,85,119,255'||pixel(14,4)!=='255,255,255,255'||
    pixel(4,14)!=='255,255,255,255'||pixel(14,14)!=='255,255,255,255')throw Error('rectangle pixels')
 const pixels=layer=>{
  c.setTransform(.85,0,0,.85,0,0)
  render(c,null,{...blank(),layers:[layer]})
  return c.getImageData(0,0,32,32).data
 }
 const plain=pixels(layer),styled=pixels({...layer,style:{}})
 if(plain.some((channel,i)=>channel!==styled[i]))throw Error('fractional zoom edges')
 const first=doc.layers[0],times=[]
 for(let i=0;i<30;i++){
  const t=performance.now()
  patch({color:i%2?'#aa2200':'#aa3300'})
  void layerList.offsetHeight
  if(i>=5)times.push(performance.now()-t)
 }
 const reused=first===doc.layers[0],color=pick().color
 apply('undo',9999)
 const undoColor=pick().color
 apply('redo',9999)
 const redoColor=pick().color
 apply({open:example()},-1)
 return {ms:times.sort((a,b)=>a-b)[12],reused,color,undoColor,redoColor}
})
console.log(result)
if(!result.reused||result.color!=='#aa2200'||result.undoColor!=='#aa3300'||result.redoColor!==result.color)throw Error('single layer transfer')
