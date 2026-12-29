// Run on a disposable copy with no installed user plugins.
const task=await useTaskSpace('Inkplane 32-34'),p=task.page('p1')
if(!(await p.url()).includes('/inkplane/target/qa34'))throw Error('expected QA copy')
const {default:assert}=await import('node:assert/strict')
assert.equal(await p.evaluate(()=>extensions.length),1)
await p.reload()
const result=await p.evaluate(()=>{
 choose(0)
 $('plugins').click()
 $('searchPlugins').value='그림자'
 searchPresets()
 const matches=market.length
 market.value='4'
 previewPreset()
 const preview=$('presetInfo').textContent
 $('installPreset').click()
 const blocked=$('installPreset').disabled
 $('runPlugin').click()
 const applied=[pick().color,pick().style.shadow]
 apply('undo',0)
 const restored=pick().color
 apply({open:example()},-1)
 return {matches,preview,blocked,applied,restored}
})
console.log(result)
assert.deepEqual(result,{matches:2,preview:'색상 #008877 · 그림자 12',blocked:true,applied:['#008877',12],restored:'#191a20'})
await p.reload()
assert.equal(await p.evaluate(()=>extensions.at(-1).name),'Lagoon')
await p.evaluate(()=>{$('plugins').click();$('removePlugin').click()})
await p.reload()
assert.equal(await p.evaluate(()=>extensions.length),1)
