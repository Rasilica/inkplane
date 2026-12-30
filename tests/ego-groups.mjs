// Prepend a disposable local editor Page p from the current Ego task space.
if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
const groupEdits=await p.evaluate(async()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const base=newLayer('rect',50,55,80,60)
 const free=newLayer('ellipse',250,55,30,30)
 const top=newLayer('rect',100,65,90,65)
 const frame={...blank(),layers:[{...base,group:7},free,{...top,group:7}]}
 check(apply({open:frame},-1),'group fixture')
 const state=()=>JSON.stringify(doc)
 const before=state()
 const indices=(...ids)=>selection.size===ids.length&&ids.every(i=>selection.has(i))
 const row=i=>layerList.querySelector('[data-pos="'+(doc.layers.length-1-i)+'"] button')
 const click=(i,mods={})=>row(i).dispatchEvent(new MouseEvent('click',{bubbles:true,...mods}))
 const key=(key,mods={})=>document.body.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,key,...mods}))
 click(0)
 check(indices(0,2)&&!$('ungroup').hidden,'ordinary group click')
 click(0,{metaKey:true})
 check(indices(0)&&pick()?.group===7,'member click')
 check(!$('selectGroup').hidden&&$('order').hidden&&$('ungroup').hidden,'member controls')
 patch({color:'#123456'})
 check(pick().color==='#123456'&&doc.layers[2].color===top.color,'member paint')
 key('ArrowRight',{shiftKey:true})
 check(pick().x===60&&doc.layers[2].x===100&&doc.layers[1].x===250,'member movement')
 const after=state()
 for(const name of ['Backspace','Delete'])key(name)
 for(const name of ['d','g'])key(name,{ctrlKey:true})
 key('g',{metaKey:true,shiftKey:true})
 check(state()===after&&indices(0),'destructive shortcut')
 key('Escape');check(indices(0,2)&&!$('editMember').hidden,'escape to group')
 key('Enter');check(indices(2)&&pick().group===7,'enter top member')
 $('selectGroup').click();check(indices(0,2),'select group')
 $('editMember').click();check(indices(2),'edit member')
 click(1,{shiftKey:true});check(indices(0,1,2),'partial group on toggle')
 click(0,{shiftKey:true});check(indices(1),'shift remove whole group')
 click(2,{ctrlKey:true});check(indices(2),'ctrl click')
 click(0,{shiftKey:true});check(indices(),'same group toggle')
 click(0);key('Escape');check(indices(),'escape to no selection')
 undo();check(doc.layers[0].x===50&&doc.layers[0].color==='#123456','move undo')
 undo();check(state()===before,'style undo')
 redo();redo();check(state()===after,'redo')
 const bytes=projectBytes()
 check(apply({open:blank()},-1),'clear')
 await readProject(new File([bytes],'members.json'))
 check(state()===after,'reload')
 choose(2);move(5,10)
 check(doc.layers[0].x===65&&doc.layers[2].x===105&&doc.layers[1].x===250,'whole group move')
 return [doc.layers.length,doc.layers[2].group]
})
console.log('Group member selection, movement, guard, restore, undo, redo and reopen',groupEdits)
const scans=await p.evaluate(()=>{
 const base=newLayer('rect',20,40,8,8)
 const layers=Array.from({length:10000},(_,i)=>i===0||i===9999?{...base,group:3}:base)
 if(!apply({open:{...blank(),layers}},0))throw Error('large groups')
 const old=members
 let calls=0
 try{
  members=i=>{calls++;return old(i)}
  for(let i=0;i<8;i++)sync()
  if(calls)throw Error('group rescanned on '+calls+' refreshes')
  choose(0)
  if(calls!==1||selection.size!==2)throw Error('wrong group scan count')
  $('editMember').click()
  if(single()!==9999||calls!==1)throw Error('top layer lookup')
  return calls
 }finally{members=old}
})
console.log('10k layers: group lookup once, no extra scan on refresh',scans)
const arranged=await p.evaluate(()=>{
 const check=(ok,why)=>{if(!ok)throw Error(why)}
 const item={...newLayer('rect',10,20,100,40),link:['style','accent'],style:{opacity:80}}
 const frame={...blank(),layers:[{...item,group:4},{...newLayer('ellipse',10,40,40,40),group:4},item]}
 check(apply({open:frame},0),'open linked')
 check(apply({layout:{axis:'row',inner:'column',align:'center',spread:true,gap:10,padding:10}},[0]),'layout')
 const before=JSON.stringify(doc)
 move(100,20);check(JSON.stringify(doc)===before,'manual move in layout')
 patch({color:'#FDFDE1',h:80})
 const [target,other,linked]=doc.layers
 check(target.h===80&&target.group===4&&other.group===4&&target.color===linked.color&&linked.h===40,'style inheritance')
 check(target.y+target.h+10===other.y,'group layout stale')
 check($('x').readOnly&&$('y').readOnly&&single()===0,'member inspector')
 undo();check(JSON.stringify(doc)===before,'style and layout undo')
 return 'linked styles and automatic group layout'
})
console.log(arranged)
