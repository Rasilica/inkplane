// Prepend a disposable local editor Page p from the current Ego task space.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const borders=await p.evaluate(async()=>{
 const assert=(ok,msg)=>{if(!ok)throw Error(msg)}
 const layer={...newLayer('rect',40,40,100,80),color:'#0055ff'}
 const frame={...blank(),width:180,height:160,background:'#ffffff',layers:[layer]}
 assert(apply({open:frame},0),'open')
 assert($('borderOn')&&!$('borderRow').hidden,'missing border control')
 const set=(key,value)=>{
  $(key).value=value
  $(key).dispatchEvent(new Event('change'))
 }
 $('borderOn').click()
 assert($('stroke').disabled,'stroke must be disabled for a border')
 const select=$('borderAlign'),css=getComputedStyle(select)
 if(select.clientWidth){
  const metrics=document.createElement('canvas').getContext('2d')
  metrics.font=css.font
  const room=select.clientWidth-parseFloat(css.paddingLeft)-parseFloat(css.paddingRight)-16
  assert([...select.options].every(o=>metrics.measureText(o.text).width<=room),'clipped align option')
 }
 set('borderColor','#ff0000')
 set('borderWidth',10)
 set('borderOpacity',100)
 const pixels=(item=pick(),tx=0,width=180)=>{
  const el=document.createElement('canvas')
  el.width=width;el.height=160
  const c=el.getContext('2d',{willReadFrequently:true})
  c.translate(tx,0)
  render(c,null,{...frame,layers:[item]})
  const bytes=c.getImageData(0,0,width,160).data
  return (x,y=80)=>Array.from(bytes.slice((y*width+x)*4,(y*width+x)*4+3)).join()
 }
 const red='255,0,0',blue='0,85,255',white='255,255,255'
 for(const [align,x0] of [['inside',40],['center',35],['outside',30]]){
  set('borderAlign',align)
  const rgb=pixels()
  assert(rgb(x0-1)===white&&rgb(x0)===red&&rgb(x0+9)===red&&rgb(x0+10)===blue,'bad border '+align)
  assert(rgb(90)===blue,'lost fill')
  assert(wasm.pick(x0+.5,80)===0,'hit missing '+align)
 }
 assert(pixels(pick(),-15,20)(18)===red,'clipped outside border culled')
 set('borderOpacity',50)
 assert(['255,127,127','255,128,128'].includes(pixels()(34)),'alpha')
 set('borderOpacity',100)
 set('radius',20)
 assert(pixels()(31,31)===white&&pixels()(31)===red,'corner')
 const style=pick().style
 const glass=pixels({...layer,style:{...style,glass:{blur:0,tint:0,refraction:0,highlight:0}}})
 assert(glass(31)===red&&glass(85)===white,'glass')
 const rotated=pixels({...layer,style:{...style,rotation:90,flipY:true}})
 assert(rotated(45)===red&&rotated(85)===blue,'rotation')
 const ellipse=pixels({...layer,kind:'ellipse',style:{border:style.border}})
 assert(ellipse(30,30)===white&&ellipse(31)===red&&ellipse(85)===blue,'ellipse')
 const photo=document.createElement('canvas')
 photo.width=100;photo.height=80
 photo.getContext('2d').fillRect(0,0,100,80)
 pictures.set('border-qa',{bitmap:photo})
 try{
  const bitmap=pixels({...layer,kind:'image',image:{id:'border-qa',zoom:100,fx:50,fy:50},style})
  assert(bitmap(31)===red&&bitmap(85)==='0,0,0','image')
 }finally{pictures.delete('border-qa')}
 const effect=extra=>pixels({...layer,style:{...style,...extra}})
 assert(effect({mask:'ellipse'})(31)===white,'mask')
 assert(['255,127,127','255,128,128'].includes(effect({opacity:50})(31)),'layer opacity')
 const inner={...style.border,align:'inside'}
 assert(effect({blend:'multiply',border:inner})(44)==='0,0,0','blend')
 assert(effect({border:{...inner,width:128}})(85)===red,'full inset')
 assert(effect({blur:8,shadow:5})(31)===red,'sharp after blur')
 const project=projectBytes()
 const original=JSON.stringify(doc)
 $('borderOn').click()
 assert(!pick().style.border&&!$('stroke').disabled,'clear')
 undo();assert(JSON.stringify(doc)===original,'undo removal')
 assert(apply({open:blank()},-1),'reset')
 await readProject(new File([project],'borders.json'))
 assert(JSON.stringify(doc)===original,'save/reopen')
 return doc.layers[0].style.border
})
console.log('Borders',borders)
{
 const passed=await p.evaluate(()=>{
  const check=(ok,why)=>{if(!ok)throw Error(why)}
  const border={color:'#112233',width:5,opacity:37,align:'center'}
  const svg=s=>'<svg width="250" height="160" xmlns="http://www.w3.org/2000/svg">'+s+'</svg>'
  const ring=kind=>({...newLayer(kind,12,20,150,80),color:'#ffddcc',style:{border,...(kind==='rect'&&{radius:18})}})
  const basic={...blank(),layers:[ring('rect'),ring('ellipse')]}
  const text=makeSvg(basic)
  if(!text.includes('stroke-opacity="0.37"'))throw Error('SVG dropped painted border')
  const back=parseSvg(text)
  check(back.layers.length===3&&back.layers[1].style.radius===18,'geometry')
  for(const l of back.layers.slice(1)){
   check(l.color==='#ffddcc'&&!l.stroke&&l.x===12&&l.w===150,'SVG changed fill or bounds')
   check(Object.keys(border).every(k=>l.style.border[k]===border[k]),'SVG changed stroke')
  }
  const circle=parseSvg(svg('<circle cx="65" cy="65" r="40" fill="#abc" stroke="#123"/>')).layers[0]
  check(circle.color==='#aabbcc'&&circle.style.border.width===1&&circle.style.border.opacity===100&&circle.style.border.color==='#112233','circle')
  for(const attrs of ['stroke="url(#secret)"','stroke="#123" stroke-width="0"','stroke="#111" stroke-width="2.4"','stroke="#111" stroke-width="129"','stroke="#000" stroke-opacity="1.01"','stroke="#000" opacity=".4"','stroke-opacity=".4"','stroke="#000" stroke-opacity=".215"']){
   let rejected=false
   try{parseSvg(svg('<rect width="40" height="30" fill="#ff3388" '+attrs+'/>'))}catch{rejected=true}
   check(rejected,attrs)
  }
  for(const style of [{border:{...border,align:'outside'}},{border:{...border,align:'inside'}},{border,opacity:65}]){
   let rejected=false
   try{makeSvg({...basic,layers:[{...ring('rect'),style}]})}catch{rejected=true}
   check(rejected,'unsafe SVG approximation')
  }
  return true
 })
 console.log('SVG center border roundtrip and rejection',passed)
}
