if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
console.log(await p.evaluate(()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const rect={...newLayer('rect',10,10,50,50),color:'#112233',style:{pinX:'end'},link:['component','CTA']}
 const layers=[rect,{...rect,y:100},{...newLayer('rect',5,200,50,50),color:'#ff0000'}]
 check(apply({open:{...blank(),width:300,height:300,layers}},[2]),'setup')
 copyStyle()
 choose([0])
 check(!canPasteStyle(),'partial family')
 choose([0,1])
 check(canPasteStyle(),'complete family')
 pasteStyle()
 check(doc.layers.every(l=>l.color==='#ff0000'),'all updated')
 check(apply('undo')&&doc.layers[1].color==='#112233','undo family')
 const before=JSON.stringify(doc)
 $('play').click()
 const width=$('previewWidth')
 width.value='390'
 width.onchange()
 const c=$('screen').firstChild
 check(c.width===390&&c.getContext('2d').getImageData(111,21,1,1).data[0]===17,'pinned preview')
 $('stop').click()
 check(JSON.stringify(doc)===before,'unchanged')
 return 'linked paste and responsive prototype OK'
}))
console.log(await p.evaluate(()=>{
 const f={...blank(),width:300,height:300}
 const link={...newLayer('rect',10,10,50,50),jump:'last',style:{pinX:'end'}}
 if(!apply({open:{version:2,active:0,frames:[{...f,layers:[link]},f]}},-1))throw Error('frames')
 $('play').click()
 for(const w of [390,768,1440]){
  $('previewWidth').value=String(w)
  $('previewWidth').onchange()
  if($('screen').firstChild.width!==w||wasm.responsive(0,w,w-270,30,true)!==1||wasm.responsive(0,w,30,30,true)!==-1)throw Error('hotspot '+w)
 }
 $('stop').click()
 return 'responsive hot spots OK'
}))
