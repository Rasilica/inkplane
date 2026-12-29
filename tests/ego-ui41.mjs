const t=await useTaskSpace('Inkplane 35-41'),p=t.page('p1')
if(!(await p.url()).includes('/inkplane/target/qa41'))throw Error('QA only')
await p.reload()
if(!await p.evaluate(()=>{ $("templates").click();const d=$("library");const ok=d.open; d.close();return ok }))throw Error("templates")
console.log((await p.snapshot()).slice(0,130))
await p.keyboard.press('Shift+/')
console.log(await p.evaluate(()=>({open:$('keys').open,keys:[...document.querySelectorAll('.tools [data-key]')].map(e=>e.dataset.key)})))
await p.keyboard.press('Escape')
console.log(await p.evaluate(()=>{
 const l={kind:'rect',x:1,y:1,w:100,h:100,color:'#008866'}
 if(!apply({open:{...blank(),width:640,height:480,layers:[l,l,l]}},-1)||!apply({group:[0,1]},-1))throw Error('setup')
 $('axis').value='row'
 $('gap').value=$('padding').value=10
 $('axis').onchange()
 $('cross').value='center'
 $('spread').checked=true
 $('spread').onchange()
 const coords=doc.layers.map(l=>[l.x,l.y])
 if(JSON.stringify(coords)!=='[[10,135],[10,245],[530,190]]')throw Error(JSON.stringify(coords))
 const overflow=['left','right'].map(k=>$(k).scrollWidth-$(k).clientWidth)
 return {coords,overflow}
}))
