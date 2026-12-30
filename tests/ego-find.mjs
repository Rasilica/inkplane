// Prepend a local QA Ego page p on an already loaded editor.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const findResult=await p.evaluate(()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const key=(e,key,options={})=>e.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,cancelable:true,key,...options}))
 const members=Array.from({length:20},(_,i)=>({...newLayer('rect',i*30,10,25,25),name:'Dial / '+i,hidden:i===18}))
 const special={...newLayer('text',300,50,100,20),name:'Panel <b>FM</b>',text:'다이얼 FM 🎛',group:7}
 members[1].group=7
 const frame={...blank(),layers:[...members,special]}
 check(apply({open:frame},0),'setup')
 const before=JSON.stringify(doc)
 check($('findLayers')&&typeof wasm.find_layers==='function','missing layer search')
 const dialog=$('findDialog'),q=$('findQuery'),items=$('findItems')
 const query=value=>{q.value=value;q.dispatchEvent(new Event('input',{bubbles:true}))}
 const first=()=>items.firstElementChild.textContent
 $('findLayers').click()
 check(dialog.open&&document.activeElement===q&&items.children.length===8,'open')
 check(first().includes(special.name)&&!items.querySelector('b'),'literal names')
 query('DIAL /')
 check(first().includes('Dial / 19')&&!items.innerText.includes('Dial / 18'),'order and visible')
 $('findNext').click()
 check(first().includes('Dial / 10'),'second page')
 $('findNext').click()
 check(items.children.length===3&&$('findNext').disabled,'last page')
 $('findPrev').click()
 check(first().includes('Dial / 10'),'previous page')
 query('not-found')
 check(!items.children.length&&$('findNext').disabled&&$('findPrev').disabled,'empty')
 query('다이얼 fm')
 check(items.children.length===1&&q.getAttribute('aria-activedescendant')===items.firstElementChild.id,'unicode')
 key(q,'Enter',{isComposing:true})
 check(dialog.open,'composing')
 key(q,'Enter')
 check(!dialog.open&&single()===20&&pick().group===7,'direct member')
 key(document.body,'f',{ctrlKey:true})
 check(dialog.open,'Ctrl+F')
 query('dial /')
 key(q,'ArrowDown')
 check(items.children[1].getAttribute('aria-selected')==='true','keyboard navigation')
 key(q,'Escape')
 check(!dialog.open&&single()===20,'cancel')
 $('findLayers').click();query('Dial / 2')
 items.firstElementChild.click()
 check(single()===2&&!dialog.open,'click')
 check(JSON.stringify(doc)===before&&$('undo').disabled,'search changed history')
 $('findLayers').click()
 check(apply({open:blank()},-1),'replace')
 check(!dialog.open||!items.children.length,'stale results')
 if(dialog.open)dialog.close()
 const far={...newLayer('rect',32000,32000,40,20),name:'Remote'}
 check(apply({open:{...blank(),layers:[far]}},-1),'remote layer')
 $('findLayers').click()
 const original=paint
 let calls=0
 paint=(...args)=>{calls++;return original(...args)}
 try{key(q,'Enter')}finally{paint=original}
 check(single()===0&&Math.abs(ox+32020*zoom-canvas.clientWidth/2)<1,'center offscreen layer')
 check(calls===1,'expected a single repaint, got '+calls)
 check(apply({open:blank()},-1),'reset')
 fit()
 return 'visible names and text, safe markup, order, cursor, pages, keyboard, IME, groups, replacement'
})
console.log(findResult)
