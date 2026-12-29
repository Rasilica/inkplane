const task=await useTaskSpace('Inkplane 35-41')
const p=task.page('p1')
if(!(await p.url()).includes('/inkplane/target/qa41'))throw Error('QA only')
console.log(await p.evaluate(()=>{
 const a={kind:'rect',x:1,y:2,w:10,h:20,color:'#123456'}
 apply({open:{...blank(),layers:[a,{...a,x:44,color:'#abcdef'}]}},0)
 function capture(mode,name,variant){
  $('linkMode').value=mode
  $('linkName').value=name
  $('variant').value=variant
  $('capture').click()
 }
 capture('component','Button','Normal')
 choose(1)
 capture('component','Button','Hover')
 capture('color','Brand','')
 const saved=JSON.stringify(library)
 loadLibrary(saved)
 try{loadLibrary('[{}]');throw Error('accepted')}catch(e){if(e.message==='accepted')throw e}
 choose(0)
 for(const i of [1,0,2]){
  $('assetList').selectedIndex=i
  $('useEntry').click()
  if(pick().x!==1||pick().color!==(i?'#abcdef':'#123456'))throw Error('variant '+i)
 }
 apply('undo',0)
 if(pick().color!=='#123456'||library.length!==3)throw Error('undo')
 return 'variants + token + undo'
}))
