// Run in an isolated Ego task with p pointing at the built editor and a disposable project.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const result=await p.evaluate(async()=>{
 const check=(ok,name)=>{if(!ok)throw Error(name)}
 const $=id=>document.getElementById(id)
 const enter=(id,value)=>{$(id).value=value;$(id).dispatchEvent(new Event('change'))}
 const rect=x=>({...newLayer('rect',x,20,100,100),color:'#ffffff'})
 const open=layers=>{
  check(apply({open:{...blank(),width:220,height:140,background:'#000000',layers}},-1),'open')
  choose(layers.map((_,i)=>i))
  sync()
 }
 const red=(x,y)=>{
  const el=document.createElement('canvas')
  el.width=220
  el.height=140
  const c=el.getContext('2d',{willReadFrequently:true})
  render(c,null,doc)
  return c.getImageData(x,y,1,1).data[0]
 }
 const xor=()=>red(40,70)===255&&red(90,70)===0&&red(140,70)===255

 open([rect(20),rect(60)])
 $('xor').click()
 check(doc.layers.length===1&&doc.layers[0].boolean[0]==='xor','xor created')
 check(xor(),'xor pixels')
 check(!$('recombine').hidden&&$('booleanOp').value==='xor','recombine visible')
 enter('booleanOp','union')
 check(doc.layers[0].boolean[0]==='union'&&red(90,70)===255,'op changed')
 $('undo').click()
 check(doc.layers[0].boolean[0]==='xor'&&xor(),'op undo')

 open([{...newLayer('path',20,20,200,100),color:'#ffffff',points:[[0,0,0,0],[10000,0,0,0],[5000,10000,0,0]],open:false,stroke:0}])
 check($('recombine').hidden&&!$('vector').hidden,'plain path panels')
 $('anchorIndex').selectedIndex=1
 $('anchorIndex').dispatchEvent(new Event('change'))
 check(+$('nodeX').value===200&&+$('nodeY').value===0,'local pixels')
 enter('nodeDX','12.5')
 check(JSON.stringify(doc.layers[0].points[1])==='[10000,0,625,0]','handle x only')
 enter('nodeY','25.5')
 check(JSON.stringify(doc.layers[0].points[1])==='[10000,2550,625,0]','anchor y only')
 check($('anchorIndex').selectedIndex===1&&+$('nodeDX').value===12.5,'selection kept')
 const before=JSON.stringify(doc.layers[0])
 for(const bad of ['','801','-801']){
  enter('nodeX',bad)
  check(JSON.stringify(doc.layers[0])===before&&+$('nodeX').value===200,'rejects '+bad)
 }
 $('undo').click()
 check(doc.layers[0].points[1][1]===0&&doc.layers[0].points[1][2]===625,'node undo')
 const path=pick()??doc.layers[0]
 check(apply({open:{...blank(),layers:[path,path]}},0),'new project')
 enter('anchorIndex','2')
 choose(1)
 check($('anchorIndex').selectedIndex===0,'new path inherited old anchor')
 enter('anchorIndex','1')
 check(apply({open:{...blank(),layers:[path,path]}},1),'switch project')
 check($('anchorIndex').selectedIndex===0,'new project inherited old anchor')
 return 'ok'
})
console.log(result)
