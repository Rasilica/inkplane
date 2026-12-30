// Prepend a disposable local Ego page p.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
console.log(await p.evaluate(async()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const a={...newLayer('rect',20,20,90,90),style:{shadow:6}},b={...a,x:150,style:{opacity:70}}
 const frame={...blank(),layers:[a,b]}
 check(apply({open:{version:2,active:0,frames:[frame,blank(),frame,blank()]}},0),'setup')
 const jump=$('jump')
 jump.value='frame3'
 jump.dispatchEvent(new Event('change'))
 check(doc.layers[0].jump==='frame3'&&wasm.destination(0,30,30)===2,'numbered link')
 const bytes=projectBytes()
 check(apply({open:JSON.parse(new TextDecoder().decode(bytes))},[0,1])&&wasm.destination(0,30,30)===2,'reopen link')
 const original=JSON.stringify(doc)
 $('plugins').click()
 check(!$('runPlugin').disabled,'plugin disabled')
 $('runPlugin').click()
 check(doc.layers.every(l=>l.color==='#5146cc')&&doc.layers[0].style.shadow===6&&doc.layers[1].style.opacity===70,'paint')
 check(apply('undo')&&JSON.stringify(doc)===original,'batch undo')
 check(apply({open:{...frame,layers:[a,{...b,link:['color','Ink']}]}},[0,1]),'link setup')
 $('plugins').click()
 check($('runPlugin').disabled,'mixed linked selection')
 $('pluginBox').close()
 documentId=newDocumentId()
 $('title').value='Local test'
 choose(0);patch({color:'#ab0123'})
 await flushBackup()
 patch({color:'#ab0124'})
 await showVersions()
 const saved=JSON.stringify(doc)
 $('compareBackup').checked=true
 const rows=$('historyList').querySelectorAll('button')
 check(rows.length>=2,'versions')
 await rows[1].onclick()
 check($('backupDiff').textContent.includes('1 / 2')&&JSON.stringify(doc)===saved&&$('versionsDialog').open,'read-only diff')
 $('compareBackup').checked=false
 $('versionsDialog').close()
 $('dirty').hidden=true
 return 'numbered links, plugin batch, undo, linked refusal, IndexedDB comparison OK'
}))
