// Prepend a disposable local editor Page p from the current Ego task space.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const alpha=await p.evaluate(async()=>{
 const check=(ok,name)=>{if(!ok)throw Error(name)}
 for(let v=0;v<=100;v++){
  const a=v===100?'':Math.floor((v*255+50)/100).toString(16).padStart(2,'0')
  check(gradientColor('#112233',v)==='#112233'+a,'alpha byte '+v)
 }
 const frame={...blank(),width:200,height:140,background:'#0000ff'}
 const panel={...newLayer('rect',0,0,200,140),color:'#ff0000'}
 const gradient={kind:'linear',angle:0,end:'#ff0000',startOpacity:0,endOpacity:100,stops:[{at:50,color:'#ff0000',opacity:50}]}
 const raster=(style,under=[])=>{
  const el=document.createElement('canvas');el.width=200;el.height=140
  const c=el.getContext('2d',{willReadFrequently:true})
  render(c,null,{...frame,layers:[...under,{...panel,style}]})
  const data=c.getImageData(0,0,200,140).data
  return (x,y=70)=>Array.from(data.slice((y*200+x)*4,(y*200+x)*4+3))
 }
 const near=(a,b,t=3)=>a.every((v,i)=>Math.abs(v-b[i])<=t)
 const line=raster({gradient})
 check(near(line(0),[0,0,255])&&near(line(99),[127,0,128])&&near(line(199),[255,0,0]),'alpha ramp')
 const clear={...gradient,endOpacity:0,stops:[{at:50,color:'#ff0000',opacity:0}]}
 const glass={blur:7,tint:100,highlight:0,refraction:0}
 const stripe={...newLayer('rect',100,0,100,140),color:'#fffefe'}
 const backdrop=raster({glass:{...glass,tint:0}},[stripe]),clearGlass=raster({gradient:clear,glass},[stripe])
 check(near(backdrop(98),clearGlass(98))&&clearGlass(98)[0]>10&&clearGlass(98)[0]<200,'transparent tint retains blur')
 const hole={...gradient,startOpacity:100,stops:[{at:50,color:'#ff0000',opacity:0}]}
 check(near(raster({gradient:hole})(100),[0,0,255]),'clear interior')
 check(near(raster({gradient:hole,glass},[stripe])(100),backdrop(100),5),'interior tint retains blur')
 check(near(raster({gradient,opacity:50})(100),[64,0,191]),'layer alpha')
 for(const g of [{kind:'radial',size:100},{kind:'angular',angle:65}]){
  const sample=raster({gradient:{...clear,x:50,y:50,...g}})
  check(near(sample(22),[0,0,255])&&near(sample(145,41),[0,0,255]),'transparent '+g.kind)
 }
 check(apply({open:{...frame,layers:[{...panel,style:{gradient}}]}},0),'rust alpha')
 const read=()=>pick().style.gradient
 const change=(el,v)=>{el.value=v;el.dispatchEvent(new Event('change',{bubbles:true}))}
 const start=$('startOpacity'),end=$('endOpacity')
 const row=()=>$('gradientStops').querySelector('.stopOpacity')
 check(start&&end&&row()&&start.value==='0'&&end.value==='100'&&row().value==='50','opacity controls')
 change(row(),0);check(read().stops[0].opacity===0,'zero stop')
 change(start,100);change(end,20)
 change($('gradientKind'),'radial')
 check(read().startOpacity===100&&read().endOpacity===20&&read().stops[0].opacity===0,'change kind')
 const before=JSON.stringify(doc)
 for(const v of [101,-1,1.2,''])for(const el of [start,end,row()]){
  change(el,v);check(JSON.stringify(doc)===before,'invalid opacity')
 }
 $('addStop').click()
 check(read().stops[0].at===25&&read().stops[0].opacity===50,'interpolate opacity')
 check(apply('undo',0)&&JSON.stringify(doc)===before,'undo add')
 $('gradientStops').querySelector('button').click()
 check($('gradientKind').querySelector('[value=legacy]').disabled,'legacy opacity loss')
 const held=JSON.stringify(doc)
 change($('gradientKind'),'legacy')
 check(JSON.stringify(doc)===held&&$('gradientKind').value==='radial','disabled legacy edit')
 const bytes=projectBytes(),state=JSON.stringify(doc)
 check(apply({open:blank()},-1),'reset')
 await readProject(new File([bytes],'alpha.json'))
 check(state===JSON.stringify(doc),'save and reopen')
 const odd={...gradient,end:'#ffffff',stops:[{at:51,color:'#ffffff',opacity:100}]}
 check(apply({open:{...frame,layers:[{...panel,style:{gradient:odd}}]}},0),'odd span')
 $('addStop').click()
 check(read().stops[0].at===25&&read().stops[0].color==='#ff7d7d'&&read().stops[0].opacity===49,'actual stop position')
 return [line(0),line(99),line(199),clearGlass(98)]
})
console.log('Gradient opacity, glass, inspector, undo and save',alpha)
