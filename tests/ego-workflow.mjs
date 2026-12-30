// Disposable local Ego Page p. Exercise public commands and controls against a real WASM build.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
console.log(await p.evaluate(()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const rect=newLayer('rect',10,10,100,50)
 const open=(layers,i=0)=>check(apply({open:{...blank(),width:220,height:300,layers}},i),'open')
 const change=(id,value)=>{const el=$(id);el.value=value;el.onchange({target:el})}
 open([rect,rect],-1)
 check($('flowWrap'),'wrap control')
 change('axis','row')
 $('flowWrap').click()
 check(doc.layout.wrap&&doc.layers[1].y===82,'row wrap')
 paper(300,300,'#ffffff')
 check(doc.layers[1].x===132&&doc.layers[1].y===16,'responsive')
 check(apply('undo')&&doc.layers[1].y===82,'undo reflow')
 for(const mode of ['component','style','color']){
  const a={...rect,link:[mode,'Button / Default']}
  const b={...rect,link:[mode,'Button / Active'],x:110,color:'#eab100',w:83}
  open([a,b,{...a,link:[mode,'Other / Disabled']}])
  check($('switchVariant').options.length===2,'family '+mode)
  change('switchVariant','Button / Active')
  check(pick().color===b.color&&pick().x===10&&pick().w===(mode==='component'?83:100),'variant '+mode)
  check(apply('undo')&&doc.layers[0].color===a.color,'undo switch')
 }
 const name='Brand / Day'
 open([{...rect,link:['color',name]}])
 loadLibrary(JSON.stringify([{mode:'color',name,value:rect.color},{mode:'color',name:'Brand / Night',value:'#124488'}]))
 check(!$('variantRow').hidden,'library variants')
 change('switchVariant','Brand / Night')
 check(pick().color==='#124488','library color')
 change('switchVariant',name)
 check(pick().color===rect.color,'restore library variant')
 const text='한글 문단과 긴단어테스트\n\n가족 👨‍👩‍👧‍👦'
 open([{...newLayer('text',0,0,76,20),text}])
 $('wrapText').click()
 check(pick().text.includes('\n\n')&&pick().text.includes('👨‍👩‍👧‍👦')&&pick().text.split('\n').length>3,'graphemes')
 check(pick().text.replace(/\s/g,'')===text.replace(/\s/g,'')&&pick().h>60,'text height')
 check(apply('undo')&&doc.layers[0].text===text,'undo text')
 open([{...rect,kind:'path',points:[[0,0,0,0],[10000,0,0,0],[10000,10000,0,0]]}])
 $('splitEdge').click()
 check(pick().points.length===4&&pick().points[1][0]===5000,'edge')
 change('anchorIndex','1')
 $('smoothNode').click()
 check(pick().points[1][2]!==0&&$('splitEdge').disabled,'smooth')
 $('smoothNode').click()
 $('removeNode').click()
 check(pick().points.length===3&&$('removeNode').disabled,'remove')
 open([rect])
 change('mask','hexagon')
 const out=document.createElement('canvas'),c=out.getContext('2d')
 render(c,null,doc)
 const sample=(x,y)=>c.getImageData(x,y,1,1).data[0]
 check(sample(12,12)===255&&sample(60,12)!==255,'hexagon')
 return 'wrap, variants, typography, nodes, mask'
}))
