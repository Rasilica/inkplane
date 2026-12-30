const t=await useTaskSpace('Inkplane 43-46'),p=t.page('p1')
if(!(await p.url()).includes('/inkplane/target/qa46'))throw Error('QA only')
await p.reload()
console.log(await p.evaluate(()=>{
 choose(17)
 patch({style:{flipY:true}})
 if($('flipY').getAttribute('aria-pressed')!=='true')throw Error('setup')
 const before=JSON.stringify(pick())
 const set={font:"serif",fontSize:32,leading:145,tracking:-2,alignText:"right",rotation:-45,flipX:true,flipY:false,gradient:'#00aaff'}
 install({version:1,name:'Tilt',set})
 $('plugins').click()
 $('runPlugin').click()
 if(!Object.entries(set).every(([k,v])=>styleValue(pick().style,k)===v))throw Error('apply')
 if($('flipY').getAttribute('aria-pressed')!=='false'||Object.hasOwn(pick().style,'flipY'))throw Error('reset')
 apply('undo',17)
 if(JSON.stringify(pick())!==before||$('flipY').getAttribute('aria-pressed')!=='true')throw Error('undo')
 return 'Tilt + undo OK'
}))
