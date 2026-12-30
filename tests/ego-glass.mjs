// Run in an isolated Ego task with p pointing at the built editor and a disposable project.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const result=await p.evaluate(async()=>{
 const check=(ok,name)=>{if(!ok)throw Error(name)}
 const sheet={...blank(),width:200,height:140,background:'#101010'}
 const rect={...newLayer('rect',20,30,160,80),color:'#ffffff',style:{radius:32}}
 const stripe={...newLayer('rect',100,0,100,140),color:'#e0e0e0'}
 const glass={blur:6,tint:0,highlight:0,refraction:0}
 const panel={...rect,style:{...rect.style,glass}}
 const pixels=(layer,options={})=>{
  const scale=options.scale??1
  const el=document.createElement('canvas')
  el.width=sheet.width*scale
  el.height=sheet.height*scale
  const c=el.getContext('2d',{willReadFrequently:true})
  c.scale(scale,scale)
  render(c,null,{...sheet,layers:[stripe,layer]})
  return c.getImageData(0,0,el.width,el.height).data
 }
 const at=(x,y,scale=1)=>4*(x*scale+y*sheet.width*scale*scale)
 const rounded=pixels(rect)
 check(rounded[at(21,31)]===16&&rounded[at(100,31)]===255,'rounded geometry')
 const plain=pixels({...rect,style:{radius:32,glass:{...glass,blur:0}}})
 check(plain[at(98,70)]===16&&plain[at(102,70)]===224,'untinted backdrop')
 for(const scale of [1,2]){
  const p=pixels(panel,{scale})
  check(p[at(21,31,scale)]===16&&p[at(180,70,scale)]===224,'clip')
  check(p[at(99,70,scale)]>45&&p[at(100,70,scale)]<205,'blur of lower layer')
  check(p[at(45,70,scale)]===16&&p[at(145,70,scale)]===224,'flat regions')
 }
 const rotated=pixels({...panel,style:{...panel.style,rotation:90,flipX:true}})
 check(rotated[at(80,70)]<30&&rotated[at(120,70)]>210&&rotated[at(99,70)]>45,'backdrop orientation')
 const half=pixels({...panel,style:{...panel.style,opacity:50,glass:{...glass,tint:100}}})
 check(Math.abs(half[at(50,70)]-136)<2,'one opacity')
 const circle=pixels({...panel,kind:'ellipse',style:{glass:{...glass,highlight:100}}})
 check(circle[at(21,31)]===16&&circle[at(99,31)]>90,'ellipse')
 const lens=extra=>pixels({...panel,style:{glass:{...glass,blur:0,highlight:100,...extra}}})
 const east=lens({lightAngle:0}),west=lens({lightAngle:180})
 check(west[at(20,70)]>east[at(20,70)]+70&&west[at(179,70)]<east[at(179,70)],'light direction')
 const turned=pixels({...panel,style:{rotation:180,glass:{...glass,blur:0,highlight:100,lightAngle:0}}})
 check(turned[at(20,70)]===west[at(20,70)],'light rotates with the shape')
 const legacy=lens({}),defaults=lens({lightAngle:225,dispersion:0})
 check(legacy.every((v,i)=>v===defaults[i]),'optional controls preserve pixels')
 const zoomed=(magnification,scale,kind='rect',rotation=0,flipX=false)=>pixels({
  ...rect,kind,x:20,y:10,w:120,h:120,style:{rotation,flipX,glass:{...glass,blur:0,magnification}}
 },{scale})
 for(const scale of [1,2,4]){
  for(const [kind,turn,flip] of [['rect',0,false],['ellipse',17,true],['rect',90,true]]){
   const magnified=zoomed(200,scale,kind,turn,flip)
   check(magnified[at(115,70,scale)]===16&&magnified[at(125,70,scale)]===224,'2x lens edge '+[scale,kind,turn])
   check(magnified[at(80,70,scale)]===16&&magnified[at(110,2,scale)]===224,'lens preserves center and outside')
  }
  const normal=zoomed(100,scale),old=zoomed(undefined,scale)
  check(old.every((v,i)=>v===normal[i]),'100% lens')
 }
 check(!lensBackdrop,'full canvas needs no replay surface')
 // The lens center may sit outside the viewport while the magnified stripe stays visible.
 for(const scale of [1,2,4]){
  const el=Object.assign(document.createElement('canvas'),{width:95*scale,height:140*scale})
  const c=el.getContext('2d',{willReadFrequently:true})
  c.scale(scale,scale)
  c.translate(-105,0)
  const pane={...rect,x:20,y:10,w:120,h:120,style:{rotation:90,flipX:true,glass:{...glass,blur:0,magnification:200}}}
  render(c,null,{...sheet,layers:[stripe,pane]})
  check(c.getImageData(5*scale,70*scale,1,1).data[0]===16,'panned lens at '+scale)
  check(c.getImageData(20*scale,70*scale,1,1).data[0]===224,'panned stripe at '+scale)
 }
 const stacked={...sheet,layers:[{...stripe,x:46},...[[0,60],[20,120]].map(([x,w])=>({
  ...rect,x,y:10,w,h:120,style:{glass:{...glass,blur:0,magnification:200}}
 }))]}
 // An offscreen lower lens must still see its own source, including the far side of the stripe.
 const crop=document.createElement('canvas').getContext('2d',{willReadFrequently:true})
 crop.canvas.width=48
 crop.translate(-10,0)
 render(crop,null,stacked)
 check(crop.getImageData(14,70,1,1).data[0]===16,'nested lens source')
 const originalDraw=draw
 let stripes=0
 draw=(ctx,l,...args)=>{
  if(l===stripe)stripes++
  return originalDraw(ctx,l,...args)
 }
 try{
  const layers=[stripe,...Array(12).fill(stacked.layers[2])]
  render(crop,null,{...sheet,layers})
  check(stripes>0&&stripes<=2,'stack replays the background at most once')
 }finally{draw=originalDraw}
 const huge={...stacked.layers[2],x:0,y:0,w:6000,h:6000}
 crop.setTransform(1,0,0,1,-3500,-3500)
 render(crop,null,{...sheet,width:6000,height:6000,layers:[huge]})
 check(lensBackdrop.width<=768&&lensBackdrop.height<=768,'bounded replay')
 const shifted={...rect,x:92,w:80,style:{glass:{...glass,blur:0,refraction:100,dispersion:100}}}
 const prism=pixels(shifted)
 check(Array.from({length:12},(_,x)=>at(92+x,70)).some(i=>prism[i]+10<prism[i+2]),'spectral edge')
 const surface=document.createElement('canvas')
 surface.width=surface.height=20
 const c=surface.getContext('2d')
 render(c,null,{...sheet,layers:[{...panel,x:20000,w:16000,h:16000}]})
 check(c.getImageData(0,0,1,1).data[0]===16,'offscreen')
 check(apply({open:{...sheet,layers:[stripe,rect]}},1),'open')
 const set=(id,value)=>{const el=$(id);el.value=value;el.dispatchEvent(new Event('change',{bubbles:true}))}
 check(!$('glassRow').hidden&&!$('radiusRow').hidden,'controls')
 set('glassPreset','clear')
 check(pick().style.glass&&$('stroke').disabled&&$('blur').disabled,'preset')
 const saved=projectBytes(),before=pick().style.glass.tint
 set('glassTint','101')
 check(pick().style.glass.tint===before,'range')
 set('glassTint','41')
 check(pick().style.glass.tint===41&&$('glassPreset').value==='custom','edit')
 check(apply('undo',1)&&pick().style.glass.tint===before,'undo')
 check($('glassLightAngle').value==='225'&&$('glassDispersion').value==='0','legacy defaults')
 set('glassLightAngle','359')
 check($('glassPreset').value==='custom'&&pick().style.glass.lightAngle===359,'direction')
 set('glassLightAngle','360')
 check(pick().style.glass.lightAngle===359,'invalid direction')
 set('glassLightAngle','225')
 check($('glassPreset').value==='clear','match defaults')
 set('glassPreset','crystal')
 check(pick().style.glass.dispersion===85&&pick().style.glass.lightAngle===300,'crystal')
 const crystal=projectBytes()
 set('glassDispersion','101')
 check(pick().style.glass.dispersion===85,'invalid dispersion')
 set('glassDispersion','0')
 check(pick().style.glass.dispersion===0&&$('glassPreset').value==='custom','no dispersion')
 check(apply('undo',1)&&$('glassPreset').value==='crystal','undo crystal')
 check(apply({open:blank()},-1),'reset before crystal')
 await readProject(new File([crystal],'crystal.inkplane.json'))
 choose(1)
 check(pick().style.glass.dispersion===85&&$('glassLightAngle').value==='300','reopen crystal')
 set('glassPreset','lens')
 check(pick().style.glass.magnification===145,'lens preset')
 set('glassMagnification','301')
 check(pick().style.glass.magnification===145,'lens range')
 set('glassMagnification','100')
 check($('glassPreset').value==='crystal','lens reset')
 check(apply('undo',1)&&$('glassPreset').value==='lens','lens undo')
 check($('glassSaturation')?.value==='100','default saturation')
 set('glassPreset','vibrant')
 check(pick().style.glass.saturation===165,'vibrant preset')
 set('glassSaturation','0')
 check(pick().style.glass.saturation===0&&$('glassPreset').value==='custom','monochrome')
 set('glassSaturation','201')
 check(pick().style.glass.saturation===0,'saturation range')
 check(apply('undo',1)&&$('glassPreset').value==='vibrant','saturation undo')
 set('glassPreset','off')
 check(!pick().style.glass&&!$('stroke').disabled&&!$('blur').disabled,'off')
 set('radius','12')
 check(pick().style.radius===12,'radius')
 const ellipse=parseSvg('<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><ellipse cx="30" cy="48" rx="12" ry="7"/></svg>').layers[0]
 check(ellipse.w===24&&ellipse.h===14,'ellipse roundtrip')
 const ring={...rect,stroke:5,style:{radius:13}}
 const restored=parseSvg(makeSvg({...sheet,layers:[ring]})).layers.at(-1)
 check(restored.style.radius===13&&restored.stroke===5&&restored.w===ring.w,'ring')
 const svg=makeSvg(doc)
 const round=parseSvg(svg)
 check(round.layers.at(-1).style.radius===12,'SVG roundtrip')
 for(const attr of ['rx="-4"','rx="4" ry="9"']){
  let bad=false
  try{parseSvg('<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><rect width="50" height="50" '+attr+'/></svg>')}catch{bad=true}
  check(bad,'unsupported SVG')
 }
 check(apply({open:blank()},-1),'reset')
 await readProject(new File([saved],'glass.inkplane.json'))
 check(doc.layers.at(-1).style.glass.tint===before,'reopen')
 let blocked=false
 try{makeSvg(doc)}catch{blocked=true}
 check(blocked,'no flatten')
 choose([0,1])
 check($('combine').hidden,'boolean guard')
 const tide=templates.find(([name])=>name==='Tide Watch')?.[1]()
 check(tide?.layers.some(l=>l.style?.glass&&l.style?.border)&&!tide.layers.some(l=>l.image),'editable glass template')
 const preset=doc.layers.at(-1).style.glass
 check(apply({open:tide},-1),'open tide')
 const send=download
 try{
  const file=await new Promise(resolve=>{download=resolve;exportPng()})
  const img=await createImageBitmap(file)
  const out=document.createElement('canvas')
  out.width=doc.width;out.height=doc.height
  const ctx=out.getContext('2d',{willReadFrequently:true})
  render(ctx,null)
  const ref=ctx.getImageData(0,0,out.width,out.height).data
  ctx.drawImage(img,0,0)
  img.close()
  const actual=ctx.getImageData(0,0,out.width,out.height).data
  check(actual.every((v,i)=>v===ref[i]),'reference vs saved PNG')
 }finally{download=send}
 return {preset,bytes:saved.length,wasm:wasm.memory.buffer.byteLength}
})
console.log(result)

const optics=await p.evaluate(()=>{
 const check=(ok,name)=>{if(!ok)throw Error(name)}
 const el=document.createElement('canvas')
 el.width=1200;el.height=900
 const c=el.getContext('2d',{willReadFrequently:true})
 const rect={...newLayer('rect',20,20,240,160),color:'#ff0000'}
 const frame={...blank(),width:300,height:220,background:'#101010'}
 const zero={blur:0,tint:0,highlight:0,refraction:0}
 const paintGlass=(glass,scale,background=frame.background)=>{
  c.setTransform(scale,0,0,scale,0,0)
  render(c,null,{...frame,background,layers:[{...rect,style:{radius:22,glass}}]})
  return c.getImageData(0,0,el.width,el.height).data
 }
 const at=(x,y,z)=>4*(x*z+(y*z)*el.width)
 const old=CanvasRenderingContext2D.prototype.getImageData
 const reads=[]
 CanvasRenderingContext2D.prototype.getImageData=function(...a){if(this!==c)reads.push(a[2]*a[3]);return old.apply(this,a)}
 try{
  const plain=paintGlass(zero,2)
  check(plain[at(32,60,2)]===16,'neutral glass')
  const solid=paintGlass({...zero,tint:100,blur:10},2)
  check(solid[at(32,60,2)]===255&&solid[at(21,21,2)]===16,'solid tint')
  paintGlass({...zero,magnification:250,saturation:100},2)
  const simple=reads.length
  const mono=paintGlass({...zero,saturation:0},1,'#ff0000')
  const saturated=paintGlass({...zero,saturation:200},1,'#786450')
  const i=at(100,80,1)
  check(mono.slice(i,i+3).every(v=>v===54)&&mono[0]===255,'saturation covers the panel only')
  check(saturated[i]===137&&saturated[i+1]===97&&saturated[i+2]===57,'double saturation')
  reads.length=0
  const effect={...zero,highlight:100}
  const a=paintGlass(effect,1),b=paintGlass(effect,4)
  const first=reads.slice()
  const effect2={...effect,blur:4,tint:15}
  paintGlass(effect2,2,'#00ff00')
  const repeated=paintGlass(effect2,2,'#0000ff')
  check(repeated[at(150,120,2)+1]===0&&repeated[at(150,120,2)+2]>=215,'no stale pixels')
  check(a[at(100,22,1)]>35&&b[at(100,22,4)]>35,'artboard rim')
  check(simple===0&&first.length===2&&first[0]===first[1],'scratch reads '+[simple,...first])
  return {simple,first}
 }finally{CanvasRenderingContext2D.prototype.getImageData=old}
})
console.log(optics)

// Allocate the input separately so that allocator growth here measures refraction.
const growth=await p.evaluate(()=>{
 const side=1024,bytes=side*side*4,ptr=wasm.buffer(bytes)
 if(!ptr)throw Error('glass buffer')
 new Uint8Array(wasm.memory.buffer,ptr,bytes).fill(159)
 const before=wasm.memory.buffer.byteLength
 if(wasm.glass(side,side,0,0,0,0,88,false,0,0,202))throw Error('invalid WASM saturation')
 if(!wasm.glass(side,side,0,0,100,0,88,false))throw Error('glass failed')
 const added=wasm.memory.buffer.byteLength-before
 for(const [angle,dispersion] of [[361,0],[1,101],[0,256],[-1,0]]){
  if(wasm.glass(side,side,0,0,100,100,88,false,angle,dispersion))throw Error('invalid WASM optics')
 }
 const pixels=new Uint8Array(wasm.memory.buffer,ptr,bytes)
 if(pixels.some(v=>v!==159))throw Error('changed uniform glass')
 if(added>256*1024)throw Error('glass scratch grew memory by '+added+' bytes')
 return added
})
console.log('Glass WASM growth after input',growth)
