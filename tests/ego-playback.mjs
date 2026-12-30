// Prepend a disposable local Ego task with p pointing at the built editor.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
try{
 await p.cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:'reduce'}]})
 console.log(await p.evaluate(async()=>{
  const check=(ok,msg)=>{if(!ok)throw Error(msg)}
  const sleep=ms=>new Promise(done=>setTimeout(done,ms))
  const page=()=>$('pageNo').textContent
  const key=name=>document.activeElement.dispatchEvent(new KeyboardEvent('keydown',{key:name,bubbles:true,cancelable:true}))
  const speed=value=>{$('autoplay').value=value;$('autoplay').onchange()}
  const layer={...newLayer('rect',0,0,300,300),jump:'last'}
  const frame=layers=>({...blank(),width:300,height:300,layers})
  check(apply({open:{version:2,active:0,frames:[frame([layer]),frame([]),frame([])]}},-1),'open')
  const before=JSON.stringify([doc,activeFrame,$('dirty').hidden])

  $('play').click()
  check(page()==='1 / 3'&&$('back').disabled&&$('autoplay').value==='0','initial')
  check([...$('autoplay').options].map(o=>o.value).join()==='0,1,3,5','speeds')
  const box=$('screen').firstChild.getBoundingClientRect()
  $('screen').firstChild.dispatchEvent(new MouseEvent('click',{bubbles:true,clientX:box.x+box.width/2,clientY:box.y+box.height/2}))
  check(page()==='3 / 3','hotspot 1 to 3')
  $('back').click()
  check(page()==='1 / 3'&&$('back').disabled,'back to 1')

  key('End');check(page()==='3 / 3','End')
  key('Home');check(page()==='1 / 3','Home')
  key('ArrowRight');check(page()==='2 / 3','right')
  check($('screen').firstChild.getAnimations().length===0,'reduced motion')
  key('Backspace');check(page()==='1 / 3','history step 1')
  key('Backspace');check(page()==='3 / 3','history step 2')
  key('Backspace');check(page()==='1 / 3'&&$('back').disabled,'history step 3')

  // A button that disables itself must not strand keyboard focus.
  $('next').focus();$('next').click()
  $('next').focus();$('next').click()
  check(page()==='3 / 3','buttons')
  key('Home');check(page()==='1 / 3','keys after disabled button')

  speed('1')
  await sleep(1200);check(page()==='2 / 3','auto next')
  await sleep(1100);check(page()==='3 / 3'&&$('autoplay').value==='0','stop at end')
  $('back').click();await sleep(1200);check(page()==='2 / 3','stays stopped')

  key('Home');speed('1')
  $('stop').click();await sleep(1200)
  check(!$('player').open&&!$('screen').firstChild&&$('autoplay').value==='0','close cancels')
  $('play').click()
  check(page()==='1 / 3'&&$('back').disabled,'history cleared on reopen')
  $('player').close()
  check(JSON.stringify([doc,activeFrame,$('dirty').hidden])===before,'document mutated')
  return 'history, keys, auto next, stop, reduced motion OK'
 }))
}finally{
 await p.evaluate(()=>{if($('player').open)$('player').close();$('dirty').hidden=true})
 await p.cdp('Emulation.setEmulatedMedia',{features:[]})
}
