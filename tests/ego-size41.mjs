const t=await useTaskSpace('Inkplane 43-46'),p=t.page('p1')
if(!(await p.url()).includes('/inkplane/target/qa46'))throw Error('QA only')
console.log(await p.evaluate(async()=>{
 window.confirm=()=>true
 const l={kind:'rect',x:1,y:1,w:2,h:2,color:'#008877',text:'a'.repeat(900)}
 const ids=Array.from({length:20000},(_,i)=>i)
 if(!apply({open:{...blank(),layers:Array(20000).fill(l)}},-1)||!apply({duplicate:ids},-1))throw Error('setup')
 const bytes=projectBytes()
 if(bytes.length<=33554432)throw Error('size')
 await flushBackup()
 if($('autosave').dataset.state!=='saved'||!$('autosave').textContent.includes('50 MB'))throw Error('backup')
 let request
 await transaction('readonly',store=>{request=store.openCursor(null,'prev')})
 const key=request.result.primaryKey
 apply({open:example()},-1)
 await restoreVersion(key)
 if(doc.layers.length!==40000||doc.layers.at(-1).text!==l.text)throw Error('reload')
 if(!apply({duplicate:ids},-1))throw Error('duplicate')
 let blocked=false
 try{projectBytes()}catch{blocked=true}
 await flushBackup()
 if($('autosave').dataset.state!=='failed'||!apply('undo',-1)||projectBytes().length!==bytes.length)throw Error('recovery')
 apply({open:example()},-1)
 if(!blocked)throw Error('limit')
 return bytes.length
}))
