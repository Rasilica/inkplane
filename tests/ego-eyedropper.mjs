// Run with p on the local editor in an isolated Ego task space.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const check=(ok,label)=>{if(!ok)throw Error(label)}
const scene=await p.evaluate(()=>{
 const target={...newLayer('rect',18,26,76,90),color:'#fe7855'}
 const stripe={...newLayer('rect',130,12,140,126),color:'#3049ee',style:{gradient:'#83f5c6'}}
 const pane={...newLayer('ellipse',156,32,80,80),color:'#feffff',style:{glass:glassPresets.vibrant}}
 if(!apply({open:{...blank(),width:300,height:170,background:'#112233',layers:[target,stripe,pane]}},[0]))throw Error('setup')
 setTool('select')
 fit()
 canvas.focus()
 return JSON.stringify(doc)
})
await p.snapshot()
const active=()=>p.evaluate(()=>tool==='eyedropper'&&$('sampleColor')?.getAttribute('aria-pressed')==='true')
const current=()=>p.evaluate(()=>JSON.stringify(doc))
await p.keyboard.press('i')
check(await active(),'I starts eyedropper')
const pointAt=async(x,y)=>p.evaluate(([x,y])=>{
 const box=canvas.getBoundingClientRect()
 return [box.left+ox+x*zoom,box.top+oy+y*zoom]
},[x,y])
const moveTo=async(x,y)=>{
 const [u,v]=await pointAt(x,y)
 await p.mouse.move(u,v,{label:'캔버스에서 색상 확인'})
}
const click=async()=>{
 await p.mouse.down({label:'색상 선택'})
 await p.mouse.up({label:'색상 적용 확인'})
}
await moveTo(194,72)
await p.waitForFunction(()=>!$('samplePreview').hidden,undefined,{timeout:2500})
const color=await p.evaluate(()=>$('samplePreview').textContent.trim().toLowerCase())
check(/^#[0-9a-f]{6}$/.test(color)&&!['#3049ee','#83f5c6','#feffff','#112233'].includes(color),'composited color '+color)
check(await current()===scene,'hover is read-only')
await click()
check(!await active(),'one shot')
const expected=JSON.parse(scene)
expected.layers[0].color=color
check((await current()).toLowerCase()===JSON.stringify(expected).toLowerCase(),'paint only the original target')
await p.keyboard.press('ControlOrMeta+z')
check(await current()===scene,'undo')
await p.evaluate(()=>{choose(0);canvas.focus()})
await p.keyboard.press('i')
await p.keyboard.press('Escape')
check(await p.evaluate(()=>single()===0&&tool==='select'&&$('samplePreview').hidden),'Escape keeps target')
await p.click('#sampleColor')
check(await active(),'inspector starts eyedropper')
await moveTo(-8,20)
await click()
check(await active()&&await current()===scene,'ignore pasteboard')
await moveTo(287,155)
await click()
check(await p.evaluate(()=>pick().color.toLowerCase()==='#112233'&&doc.background==='#112233'),'sample artboard')
await p.keyboard.press('ControlOrMeta+z')
await p.evaluate(()=>{choose(-1);canvas.focus()})
await p.keyboard.press('i')
await moveTo(50,60)
await click()
check(await p.evaluate(()=>doc.background.toLowerCase()==='#fe7855'&&!selection.size),'background target')
await p.keyboard.press('ControlOrMeta+z')
check(await current()===scene,'restore background')
const guards=await p.evaluate(()=>{
 const key=(node,mods={})=>node.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,key:'i',...mods}))
 const idle=()=>tool==='select'
 choose([0,1]);key(canvas)
 if(!idle())return false
 choose(0)
 for(const mod of [{isComposing:true},{altKey:true},{repeat:true},{shiftKey:true}]){
  key(canvas,mod)
  if(!idle())return false
 }
 key($('hex'))
 if(!idle())return false
 key(canvas)
 choose(1)
 return idle()&&single()===1&&$('samplePreview').hidden
})
check(guards,'multi-selection, typing, modifiers, stale selection')
const feedback=await p.evaluate(async()=>{
 choose(0)
 toggleSampler()
 const b=canvas.getBoundingClientRect()
 const e={clientX:b.left+ox+56*zoom,clientY:b.top+oy+56*zoom}
 const read=ctx.getImageData,reads=[]
 const previous=doc
 try{
  ctx.getImageData=function(x,y,w,h){
   reads.push([w,h])
   return read.call(this,x,y,w,h)
  }
  for(let i=0;i<200;i++)canvas.onpointermove(e)
  await new Promise(r=>requestAnimationFrame(r))
  if(reads.length!==1||reads[0].join()!=='1,1'||$('samplePreview').textContent!=='#FE7855')return false
  commitSample(e)
  if(tool!=='select'||doc!==previous||$('redo').disabled)return false
  toggleSampler()
  ctx.getImageData=()=>{throw Error('simulated read failure')}
  commitSample(e)
  return tool==='select'&&doc===previous&&$('samplePreview').hidden&&!$('notice').hidden
 }finally{ctx.getImageData=read}
})
check(feedback,'one read per frame, same-color no-op and failed read')
console.log('Canvas sample, undo, shortcuts, cancel and background',color)
