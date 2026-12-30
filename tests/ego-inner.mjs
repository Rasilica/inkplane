// Use a disposable local editor Page p from the current Ego task space.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const inner=await p.evaluate(async()=>{
 const check=(ok,why)=>{if(!ok)throw Error(why)}
 const layer={...newLayer('rect',40,40,100,80),color:'#4080ff'}
 const base={...blank(),width:180,height:160,layers:[layer]}
 const effect={color:'#000000',opacity:100,x:10,y:0,blur:0,spread:0}
 const image=(extra={},item=layer)=>{
  const el=document.createElement('canvas')
  el.width=180;el.height=160
  const c=el.getContext('2d',{willReadFrequently:true})
  render(c,null,{...base,layers:[{...item,style:{innerShadow:effect,...extra}}]})
  const data=c.getImageData(0,0,180,160).data
  return (x,y=80)=>Array.from(data.subarray(4*(y*180+x),4*(y*180+x)+3)).join()
 }
 const black='0,0,0',white='255,255,255',fill='64,128,255'
 const sharp=image()
 check(sharp(38)===white&&sharp(44)===black&&sharp(50)===fill&&sharp(130)===fill,'inner edge')
 const invert=image({flipX:true})
 check(invert(44)===fill&&invert(136)===black,'flip')
 const rotate=image({rotation:90})
 check(rotate(90,35)===black&&rotate(90,49)===fill&&rotate(45)===white,'rotation')
 const ellipse=image({},{...layer,kind:'ellipse'})
 check(ellipse(44)===black&&ellipse(44,44)===white,'ellipse')
 check(image({radius:30})(42,42)===white&&image({mask:'diamond'})(42,58)===white,'corner or mask')
 check(image({innerShadow:{...effect,x:0,spread:40}})(90)===black,'no hole')
 const off=image({radius:29,innerShadow:{...effect,x:0}})
 const clean=image({radius:29,innerShadow:null})
 for(let i=40;i<70;i++)for(let j=40;j<70;j++)check(off(i,j)===clean(i,j),'zero shadow seam')
 check(image({opacity:0})(44)===white,'invisible')
 check(['32,64,127','32,64,128'].includes(image({innerShadow:{...effect,opacity:50}})(44)),'alpha')
 const color=image({border:{color:'#ff0000',align:'inside',width:3,opacity:100}})
 check(color(41)==='255,0,0'&&color(44)===black,'border order')
 const soft=image({innerShadow:{...effect,blur:4}})
 const b=x=>Number(soft(x).split(',')[2])
 check(soft(38)===white&&b(42)<b(48)&&b(48)<b(52)&&b(52)<b(60)&&soft(80)===fill,'blur')
 const pane=image({glass:{blur:0,tint:0,highlight:0,refraction:0}})
 check(pane(44)===black&&pane(80)===white,'glass')
 const both={innerShadow:{...effect,blur:4},glass:{blur:2,tint:0,highlight:0,refraction:0}}
 const stack=image(both)
 check(stack(43)!==white&&stack(82)===white&&stack(38)===white,'shared glass scratch')
 for(const [w,h] of [[16384,16384],[1,16384],[16384,1]]){
  image({innerShadow:{...effect,blur:64,spread:64}},{...layer,w,h})
  check(paintScratch.width<=768&&paintScratch.height<=768,'scratch too large')
 }
 check(image(both)(48)===stack(48),'scratch state leaked')
 const photo=document.createElement('canvas')
 photo.width=100;photo.height=80
 const bitmap=photo.getContext('2d')
 bitmap.fillStyle=layer.color;bitmap.fillRect(0,0,100,80)
 pictures.set('shadow-qa',{bitmap:photo})
 try{
  const raster=image({radius:12},{...layer,kind:'image',image:{id:'shadow-qa',zoom:100,fx:50,fy:50}})
  check(raster(44)===black&&raster(80)===fill&&raster(40,40)===white,'image bounds')
 }finally{pictures.delete('shadow-qa')}
 check(apply({open:base},0),'open')
 check($('innerOn')&&!$('innerRow').hidden,'inner control')
 const change=(id,v)=>{$(id).value=v;$(id).dispatchEvent(new Event('change'))}
 $('innerOn').click()
 check($('stroke').disabled&&!$('innerFields').hidden&&pick().style.innerShadow.opacity===35,'enable')
 for(const [k,v] of Object.entries(effect))change('inner'+k[0].toUpperCase()+k.slice(1),v)
 for(const [k,v] of Object.entries(effect))check(pick().style.innerShadow[k]===v,k)
 change('innerX',-129)
 check(pick().style.innerShadow.x===10&&$('innerX').value==='10','invalid x')
 change('innerBlur',3.5)
 check(pick().style.innerShadow.blur===0&&$('innerBlur').value==='0','invalid blur')
 const data=projectBytes()
 let rejected=false
 try{makeSvg(doc)}catch(e){rejected=e.message==='effect'}
 check(rejected,'unrepresentable effect lost in SVG')
 $('innerOn').click()
 check(!pick().style?.innerShadow&&!$('stroke').disabled&&$('innerFields').hidden,'clear')
 check(apply('undo',0)&&pick().style.innerShadow.x===10&&$('innerX').value==='10','undo')
 check(apply('redo',0)&&!pick().style?.innerShadow,'redo')
 check(apply({open:blank()},-1),'reset')
 await readProject(new File([data],'inset.json'))
 choose(0)
 check(pick().style.innerShadow.color==='#000000'&&$('innerOn').getAttribute('aria-pressed')==='true','reopen')
 return [b(42),b(48),b(52),b(60)]
})
console.log('Inner shadow ramp',inner)
