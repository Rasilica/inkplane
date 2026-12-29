const t=await useTaskSpace('Inkplane 55'),p=t.page('p1')
if(!(await p.url()).includes('/inkplane/target/qa55'))throw Error('QA only')
await p.reload()
const result=await p.evaluate(async()=>{
 const old=transaction
 transaction=async()=>{throw Error('quota')}
 HTMLAnchorElement.prototype.click=()=>{}
 $('add').click()
 await flushBackup()
 save()
 const event=new Event('beforeunload',{cancelable:true})
 window.onbeforeunload(event)
 window.confirm=()=>false
 const protectedEdit=event.defaultPrevented&&!replaceDocument(blank(),'new')
 $('confirmed').click()
 const safe=protectedEdit&&$('dirty').hidden
 $('add').click()
 if(!$('confirmed').hidden||$('dirty').hidden)throw Error('stale confirmation')
 window.confirm=()=>true
 const l={kind:'rect',x:1,y:2,w:10,h:10,color:'#abcdef',text:'a'.repeat(900)}
 apply({open:{...blank(),layers:Array(26000).fill(l)}},-1)
 changeFrame('copyframe')
 const copy=$('boards').length===1
 const file=new File([JSON.stringify({...blank(),layers:Array(50000).fill({...l,style:{opacity:0}})})],'input.json')
 await readProject(file)
 let compact=false
 try{
  const saved=new File([projectBytes()],'compact.json')
  apply({open:example()},-1)
  await readProject(saved)
  compact=doc.layers.length===50000&&doc.layers.at(-1).text===l.text&&doc.layers.at(-1).style.opacity===0
 }catch{}
 replaceDocument(blank(),'same')
 transaction=old
 for(let i=0;i<2;i++){
  replaceDocument(blank(),'same')
  for(let j=0;j<6;j++){$('add').click();await flushBackup()}
 }
 let req
 await transaction('readonly',s=>{req=s.getAll()})
 const groups={}
 for(const r of req.result.filter(r=>r.name==='same'))groups[r.documentId]=(groups[r.documentId]||0)+1
 return {safe,copy,compact,groups:Object.values(groups).slice(-2)}
})
console.log(result)
if(!result.safe||!result.copy||!result.compact||result.groups.join()!=='5,5')throw Error('regression')
