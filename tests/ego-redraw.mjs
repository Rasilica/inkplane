// Prepend a disposable local editor Page p from the current Ego task space.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const redraw=await p.evaluate(()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const layers=Array.from({length:10000},(_,i)=>({
  ...newLayer(i%4?'rect':'ellipse',i%100*10,Math.floor(i/100)*10,8,8),
  ...(i%17?{}:{style:{radius:0,opacity:70}}),color:i%2?'#e0c0f0':'#1a7a70'
 }))
 // Opacity is GPU-batchable now. Keep a rounded shape to exercise the CPU path.
 layers[1]={...layers[1],style:{radius:2}}
 const base={...blank(),width:1000,height:1000,layers}
 check(apply({open:base},5050),'open')
 zoom=.86;ox=25.625;oy=30.25;paint()
 // Stabilize the readback path before comparing. Repeated reads can switch rasterizers.
 for(let i=0;i<4;i++)ctx.getImageData(0,0,2,2)
 resetRedraw();paint()
 const original=draw,fail=canvas.dataset.mode
 check(fail==='canvas','GPU forced')
 let count=0,checked=0
 const same=why=>{
  const read=()=>new Uint32Array(ctx.getImageData(0,0,canvas.width,canvas.height).data.buffer)
  const a=read()
  resetRedraw();paint()
  const b=read()
  const at=a.findIndex((v,i)=>b[i]!==v)
  check(at===-1,why+' mismatch '+at%canvas.width+','+Math.floor(at/canvas.width)+' '+a[at]+' '+b[at])
  checked++
 }
 const local=(why,change,limit=100)=>{
  count=0
  change()
  const draws=count
  check(draws>0&&draws<limit,why+' drew '+draws+' of 10000')
  same(why)
  return draws
 }
 const full=(why,change)=>{
  count=0;change()
  check(count>5000,why+' full redraw required, got '+count)
  same(why)
 }
 draw=(...args)=>{count++;original(...args)}
 try{
  const once=local('one color',()=>patch({color:'#ff0033'}))
  local('resize',()=>patch({w:15,h:12}))
  local('border',()=>patch({style:{radius:5,border:{color:'#08203A',width:6,opacity:70,align:'outside'}}}),256)
  local('move',()=>move(-8,3),256)
  local('undo',()=>apply('undo',[5050]),256)
  local('redo',()=>apply('redo',[5050]),256)
  local('new selection',()=>choose(5151),256)
  local('no selection',()=>choose(-1),256)
  local('edge',()=>choose(0),256)
  local('outside',()=>move(-16,-12),256)
  full('resize surface',()=>{sizeCanvas();paint()})
  full('pan',()=>{ox+=.25;paint()})
  full('zoom',()=>{zoom=.8;paint()})
  full('multi',()=>choose([5100,5200]))
  choose(5090)
  full('inner shadow',()=>patch({style:{innerShadow:{color:'#000000',opacity:30,x:2,y:2,blur:3,spread:1}}}))
  full('glass',()=>patch({style:{glass:{blur:4,refraction:70,tint:20,highlight:65}}}))
  full('behind glass',()=>apply({move:[[2051],2,2]},5090))
  full('clear glass',()=>patch({style:undefined}))
  paint()
  local('preview',()=>{drag={moving:true,dx:5,dy:2};paint()},256)
  local('preview again',()=>{drag={moving:true,dx:-6,dy:-3};paint()},256)
  full('guide',()=>{drag={moving:true,dx:1,dy:0,gx:10};paint()})
  full('clear guide',()=>{drag=null;paint()})
  full('marquee',()=>{drag={marquee:true,x:70,y:50,w:200,h:200};paint()})
  drag=null;choose(5090)
  choose(5050)
  let failed=false
  const counted=draw
  draw=()=>{throw Error('discarded frame')}
  try{move(2,1)}catch(e){failed=e.message==='discarded frame'}finally{draw=counted}
  check(failed,'injected failure did not run')
  full('recover',paint)
  const cluster=Array.from({length:65},(_,i)=>4646+Math.floor(i/8)*100+i%8)
  local('64 layers',()=>check(apply({move:[cluster.slice(0,64),3,1]},5050),'move 64'),512)
  full('65 layers',()=>apply({move:[cluster,-2,1]},5050))
  full('beyond screen',()=>move(-2000,-1500))
  count=0
  patch({color:'#abc789'})
  check(count===0&&pick().color==='#abc789','offscreen update')
  same('offscreen update')
  full('back onscreen',()=>move(2000,1500))
  full('large area',()=>patch({w:700}))
  full('large surface',()=>{canvas.dispatchEvent(new Event('contextrestored'))})
  full('paper',()=>paper(1000,1000,'#002246'))
  return {once,checked}
 }finally{draw=original;drag=null}
})
console.log('CPU single edit draws, full RGBA matches',redraw)
