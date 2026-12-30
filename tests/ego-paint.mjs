// Prepend an Ego Page p with a disposable local editor already open.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const result=await p.evaluate(async()=>{
 const check=(ok,name)=>{if(!ok)throw Error(name)}
 const panel={...newLayer('rect',0,0,240,160),color:'#ff0000'}
 const gradient={kind:'linear',angle:0,end:'#0000ff',stops:[{at:50,color:'#ffffff'}]}
 const radial={kind:'radial',x:25,y:50,size:50,end:'#0000ff',stops:[]}
 const angular={kind:'angular',x:50,y:50,angle:0,end:'#0000ff',stops:[]}
 const frame={...blank(),width:240,height:160,background:'#4080c0'}
 const raster=(style,l=panel,extra=[])=>{
  const el=document.createElement('canvas')
  el.width=240;el.height=160
  const c=el.getContext('2d',{willReadFrequently:true})
  render(c,null,{...frame,layers:[{...l,style},...extra]})
  const data=c.getImageData(0,0,240,160).data
  return (x,y)=>Array.from(data.slice(4*(x+240*y),4*(x+240*y)+3))
 }
 const near=(a,b,t=4)=>a.every((x,i)=>Math.abs(x-b[i])<=t)
 const linear=raster({gradient})
 check(near(linear(0,120),[255,0,0])&&near(linear(120,40),[255,255,255])&&near(linear(239,20),[0,0,255]),'multi-stop ramp')
 const down=raster({gradient:{...gradient,angle:90}})
 check(near(down(120,0),[255,0,0])&&near(down(5,159),[0,0,255]),'axis angle')
 const flipped=raster({gradient,flipX:true})
 check(near(flipped(0,40),[0,0,255]),'flipped coordinates')
 const spot=raster({gradient:radial})
 check(near(spot(60,80),[255,0,0])&&near(spot(120,80),[0,0,255]),'radial origin')
 const wheel=raster({gradient:angular})
 check(near(wheel(120,140),[191,0,64])&&near(wheel(119,20),[64,0,191]),'angular direction')
 const under={...panel,color:'#808080'}
 const mixed=raster({blend:'multiply'},under,[{...under,x:180,color:'#fcfcfc'}])
 check(near(mixed(30,70),[32,64,96])&&near(mixed(190,70),[252,252,252]),'blend restore')
 check(near(raster({blend:'screen'},under)(33,55),[160,192,224]),'screen')
 const glass={blur:0,refraction:0,highlight:0,tint:50}
 check(near(raster({gradient,glass})(120,50),[159,191,223]),'glass tint')
 const legacy=raster({gradient:'#0000ff'})
 check(near(legacy(119,79),[128,0,127]),'legacy diagonal')
 let blocked=false
 try{makeSvg({...frame,layers:[{...panel,style:{blend:'multiply'}}]})}catch{blocked=true}
 check(blocked,'unsupported blend exported')
 check(apply({open:{...frame,layers:[panel]}},0),'open')
 const set=(id,value)=>{
  const input=$(id);check(input&&!input.disabled&&!input.closest('[hidden]'),'missing control '+id)
  input.value=value;input.dispatchEvent(new Event('change',{bubbles:true}))
 }
 check($('blend')&&$('gradientKind'),'paint controls')
 set('blend','multiply')
 check(pick().style.blend==='multiply','blend input')
 $('gradientOn').click()
 check(typeof pick().style.gradient==='string','legacy enable')
 set('gradientKind','linear');set('gradientAngle','97')
 set('gradient','#123456')
 $('addStop').click()
 const read=()=>pick().style.gradient
 check(read().angle===97&&read().end==='#123456'&&read().stops[0].at===50,'geometry')
 const editStop=(type,v)=>{
  const el=$('gradientStops').querySelector('input[type='+type+']')
  el.value=v;el.dispatchEvent(new Event('change',{bubbles:true}))
 }
 editStop('number','60')
 editStop('color','#067843')
 check(read().stops[0].color==='#067843'&&read().stops[0].at===60,'stop edit')
 const before=JSON.stringify(read())
 set('gradientAngle','360')
 check(JSON.stringify(read())===before,'invalid angle')
 for(let i=0;i<5;i++)$('addStop').click()
 check(read().stops.length===6&&$('addStop').disabled,'stop limit')
 const all=JSON.stringify(read())
 editStop('number',String(read().stops[1].at))
 check(JSON.stringify(read())===all,'duplicate stop')
 $('gradientStops').querySelector('button').click()
 check(read().stops.length===5,'remove stop')
 check(apply('undo',0)&&JSON.stringify(read())===all,'single undo')
 set('gradientKind','radial')
 set('gradientX','22');set('gradientY','61');set('gradientSize','109')
 check(read().x===22&&read().y===61&&read().size===109&&read().angle===undefined&&read().stops.length===6,'radial edit')
 set('gradientKind','angular')
 check(read().x===22&&read().y===61&&read().angle===0&&read().size===undefined,'angular edit')
 const bytes=projectBytes(),saved=JSON.stringify(doc)
 set('blend','')
 check(!('blend' in pick().style),'clear blend')
 $('gradientOn').click()
 check(!read(),'clear gradient')
 check(apply({open:blank()},-1),'reset')
 await readProject(new File([bytes],'mixed.inkplane.json'))
 check(JSON.stringify(doc)===saved,'project roundtrip')
 return {blend:doc.layers[0].style.blend,stops:doc.layers[0].style.gradient.stops.length}
})
console.log(result)

const report=await p.evaluate(()=>{
 const list=Array.from({length:2400},(_,i)=>({
  kind:i%2?'ellipse':'rect',x:i%60*5,y:Math.floor(i/60)*6,w:7,h:8,color:i%5?'#3988dc':'#dd2255',
  stroke:i%4===0?1:0,style:i%3===0?{opacity:48,gradient:'#ff8899'}:i%3===1?{blend:'multiply',radius:i%2?0:2}:undefined
 }))
 const check=(v,msg)=>{if(!v)throw Error(msg)}
 const frame={...blank(),width:330,height:270,layers:list}
 const el=document.createElement('canvas');el.width=495;el.height=405
 const c=el.getContext('2d',{willReadFrequently:true})
 c.scale(1.5,1.5)
 const raw=c.save,drawCount=()=>{saves++;raw.call(c)}
 let saves=0
 c.save=drawCount
 render(c,null,frame)
 const actual=c.getImageData(0,0,el.width,el.height).data
 c.save=raw
 c.fillStyle=frame.background;c.fillRect(0,0,330,270)
 for(const l of list){
  c.save()
  c.globalAlpha=(l.style?.opacity??100)/100
  c.globalCompositeOperation=l.style?.blend??'source-over'
  drawContent(c,l,l.style||{})
  c.restore()
 }
 const expected=c.getImageData(0,0,el.width,el.height).data
 check(actual.every((x,i)=>x===expected[i]),'styled fast path color/alpha')
 check(saves<=2,'excessive layer saves '+saves)
 return {saves,pixels:actual.length/4}
})
console.log(report)

const ok=await p.evaluate(()=>{
 const saved=CanvasRenderingContext2D.prototype.createConicGradient
 const d=doc
 try{
  CanvasRenderingContext2D.prototype.createConicGradient=undefined
  const paint={kind:'angular',angle:15,x:50,y:50,end:'#445566',stops:[]}
  const test={...blank(),layers:[{...newLayer('rect',0,0,120,80),style:{gradient:paint}}]}
  const denied=!apply({open:test},0)&&doc===d
  return denied&&!apply({open:{version:2,active:0,frames:[blank(),test]}},-1)&&doc===d
 }finally{CanvasRenderingContext2D.prototype.createConicGradient=saved}
})
if(!ok)throw Error('angular unsupported mutated document')
console.log('unsupported angular blocked on single and multi-frame open')

const group=await p.evaluate(()=>{
 const n=2400
 const layers=Array.from({length:n},(_,i)=>({kind:i%2?'rect':'ellipse',x:i%60*5,y:Math.floor(i/60)*6,w:4,h:4,color:'#1455aa'}))
 const frame={...blank(),width:360,height:300,layers}
 if(!apply({open:frame},layers.map((_,i)=>i)))throw Error('selection')
 const el=document.createElement('canvas');el.width=frame.width;el.height=frame.height
 const c=el.getContext('2d',{willReadFrequently:true})
 const original=c.save
 let saves=0
 c.save=()=>{saves++;original.call(c)}
 render(c,{moving:true,dx:9,dy:11},frame)
 const pixels=c.getImageData(0,0,360,300).data
 c.save=original
 render(c,null,{...frame,layers:layers.map(l=>({...l,x:l.x+9,y:l.y+11}))})
 const expected=c.getImageData(0,0,360,300).data
 if(!pixels.every((v,i)=>v===expected[i]))throw Error('multi-select positions')
 if(saves>2)throw Error('multi-select saves '+saves)
 const alternate=layers.map((_,i)=>i).filter(i=>i%2)
 choose(alternate)
 render(c,{moving:true,dx:9,dy:11},frame)
 const mix=c.getImageData(0,0,360,300).data
 render(c,null,{...frame,layers:layers.map((l,i)=>i%2?{...l,x:l.x+9,y:l.y+11}:l)})
 const ref=c.getImageData(0,0,360,300).data
 if(!mix.every((v,i)=>v===ref[i]))throw Error('alternating selection')
 return {saves,moved:n}
})
console.log(group)
const outputs=await p.evaluate(()=>{
 const plain={...newLayer('rect',30,20,180,100),color:'#2992ff'}
 const base={...blank(),width:250,height:210,layers:[plain]}
 const stage=(gradient,blend)=>({...base,layers:[{...plain,style:{gradient,blend}}]})
 const line={kind:'linear',angle:0,end:'#93eeaa',stops:[{at:54,color:'#002222'}]}
 const one=stage(line,'multiply'),remote=stage(line,'difference'),local=stage({...line,angle:90},'multiply')
 const before=confirm
 try{
  if(!apply({open:local},0))throw Error('invalid draft')
  window.confirm=()=>true
  offline={host:false,id:documentId,token:'qa',pending:[],base:one}
  const mixed=mergeOffline(remote,'qa',0)
  if(mixed.layers[0].style.gradient.angle!==90||mixed.layers[0].style.blend!=='difference')throw Error('separate fields')
  const conflict=mergeOffline(stage({...line,angle:180},'screen'),'qa',0)
  if(conflict.layers[0].style.gradient.angle!==180||conflict.layers[0].style.blend!=='screen')throw Error('conflict')
  const legacy=stage('#ee9933','multiply')
  const old=mergeOffline(legacy,'qa',0)
  if(old.layers[0].style.gradient!=='#ee9933')throw Error('legacy atomic property')
  return 'offline gradient/independent blend/host conflict/legacy'
 }finally{offline=null;window.confirm=before}
})
console.log(outputs)
