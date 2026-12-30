// Prepend an Ego Page p with a disposable local editor already open.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const check=(ok,label)=>{if(!ok)throw Error(label)}
const loadRamp=async(kind='linear',extra={},style={})=>{
 const page=await p.evaluate(({kind,extra,style})=>{
  const gradient={kind,end:'#daa045',stops:[{at:25,color:'#d59afa'},{at:75,color:'#3051ac'}],
   ...(kind!=='linear'&&{x:50,y:50}),...(kind==='radial'?{size:80}:{angle:0}),...extra}
  const l={...newLayer('rect',120,120,240,160),style:{radius:22,...style,gradient}}
  if(!apply({open:{...blank(),width:480,height:400,layers:[l]}},0))throw Error('open')
  fit()
  const {x,y}=canvas.getBoundingClientRect()
  return {x:x+ox,y:y+oy,z:zoom,before:revision,ready:!!$('gradientHandles')&&!$('gradientHandles').hidden}
 },{kind,extra,style})
 check(page.ready,'missing gradient handles control')
 await p.snapshot()
 return page
}
const active=()=>p.evaluate(()=>$('gradientHandles').getAttribute('aria-pressed')==='true')
const moveRamp=async(view,start,end,inspect)=>{
 const pos=([x,y])=>[view.x+view.z*x,view.y+view.z*y]
 await p.mouse.move(...pos(start),{label:'그라디언트 조절점에 커서 놓기'})
 await p.mouse.down({label:'조절점 잡고 이동 시작'})
 try{
  await p.mouse.move(...pos(end),{steps:6,label:'새 위치로 조절점 이동'})
  if(inspect)await inspect()
 }finally{await p.mouse.up({label:'그라디언트 편집 마치기'})}
}
const getRamp=()=>p.evaluate(()=>doc.layers[0].style.gradient)
const v=await loadRamp('linear',{startOpacity:0,endOpacity:85,stops:[{at:60,color:'#123456',opacity:17}]})
await p.click('#gradientHandles')
check(await active(),'handles did not start')
await moveRamp(v,[360,200],[240,280],async()=>{
 check(await p.evaluate(n=>revision===n&&doc.layers[0].style.gradient.angle===0&&drag?.layer?.style.gradient.angle===90,v.before),'preview changed original or missed handle')
})
check((await getRamp()).angle===90,'linear end')
const moved=await getRamp()
check(moved.startOpacity===0&&moved.endOpacity===85&&moved.stops[0].opacity===17,'handle dropped opacity')
check(await p.evaluate(n=>revision===n+1,v.before),'expected one edit')
await p.keyboard.press('ControlOrMeta+z')
check((await getRamp()).angle===0,'expected one-step undo')
const activate=async(...args)=>{
 const view=await loadRamp(...args)
 await p.evaluate(()=>canvas.focus())
 if(!await active())await p.keyboard.press('g')
 check(await active(),'G did not activate gradient editing')
 return view
}
const linear=await activate()
await moveRamp(linear,[180,200],[345,160])
check((await getRamp()).stops[0].at===74,'stop crossed its neighbor')
check(await active(),'keep handles after commit')
await moveRamp(linear,[360,200],[150,270],()=>p.keyboard.press('Escape'))
check(!await active()&&(await getRamp()).angle===0,'escape did not cancel')
check(await p.evaluate(()=>single()===0),'escape lost layer')
const rotated=await activate('linear',{}, {rotation:90,flipX:true})
await moveRamp(rotated,[240,260],[240,224])
check((await getRamp()).stops[0].at===40,'flipped stop position')
await moveRamp(rotated,[240,80],[160,200])
check((await getRamp()).angle===90,'rotated end')
const radial=await activate('radial')
await moveRamp(radial,[240,200],[180,160])
let fill=await getRamp()
check(fill.x===25&&fill.y===25&&fill.size===80,'radial center')
await moveRamp(radial,[276,160],[300,160])
check((await getRamp()).size===100,'radial size')
await moveRamp(radial,[210,160],[240,160])
check((await getRamp()).stops[0].at===50,'radial stop')
const angle=await activate('angular')
await moveRamp(angle,[300.8,200],[240,260.8])
check((await getRamp()).angle===90,'angular zero')
await moveRamp(angle,[179.2,200],[240,139.2])
check((await getRamp()).stops[0].at===50,'angular stop')
await moveRamp(angle,[240,200],[240,320])
check((await getRamp()).y===100,'angular center clamp')
const click=await activate()
await moveRamp(click,[360,200],[360,200])
check(await p.evaluate(n=>revision===n,click.before),'no-op edit changed revision')
await p.keyboard.press('h')
check(!await active(),'hand tool left handles on')
await p.keyboard.press('v')
await p.evaluate(()=>styleChange('gradient','#fdd835'))
check(await p.evaluate(()=>$('gradientHandles').hidden),'legacy ramp advertised handles')
await p.keyboard.press('g')
check(!await active()&&await getRamp()==='#fdd835','legacy was converted')
const circle=await activate('angular',{stops:[{at:15,color:'#779944'}]})
const around=at=>[circle.x+circle.z*(240+60.8*Math.cos(at*Math.PI/50)),circle.y+circle.z*(200+60.8*Math.sin(at*Math.PI/50))]
await p.mouse.move(...around(15),{label:'회전 중간점에 커서 놓기'})
await p.mouse.down({label:'중간점 회전 시작'})
try{
 for(const at of [25,40,55,70,80])await p.mouse.move(...around(at),{steps:3,label:'원주를 따라 색상 이동'})
}finally{await p.mouse.up({label:'반 바퀴 넘게 돌린 뒤 놓기'})}
const percent=(await getRamp()).stops[0].at
check(percent===80,'angular stop crossed half a turn: '+percent)
console.log('Ego gradient editing: angle, stops, center, size, rotation, flip, undo, escape, no-op, tool, legacy')
