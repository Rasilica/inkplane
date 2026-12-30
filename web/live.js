// Loaded only by the optional local MCP viewer, after the editor initializes.
;(()=>{
 const box=document.createElement('dialog'),status=document.createElement('span')
 const view=document.createElement('canvas'),bar=document.createElement('header')
 const pause=document.createElement('button')
 box.style.cssText='width:100vw;height:100dvh;max-width:none;max-height:none;border:0;padding:0;background:#171719;color:white;overflow:auto'
 bar.style.justifyContent='space-between'
 status.setAttribute('role','status')
 status.textContent='Inkplane · Waiting for a draft'
 view.style.cssText='display:block;max-width:94%;height:auto;margin:4vh auto;box-shadow:0 12px 40px #0004'
 view.hidden=true
 view.setAttribute('aria-label','Inkplane preview')
 pause.textContent='Pause'
 pause.onclick=()=>{
   const paused=pause.textContent==='Pause'
   pause.textContent=paused?'Resume':'Pause'
   pause.setAttribute('aria-pressed',String(paused))
 }
 bar.append(status,pause)
 box.append(bar,view)
 document.body.append(box)
 box.oncancel=e=>e.preventDefault()
 box.showModal()
 let after=0,cache=new Map()
 async function update(){
   const response=await fetch('state?after='+after,{cache:'no-store',signal:AbortSignal.timeout(5000)})
   if(response.status===204){
     if(!status.textContent.startsWith('Inkplane · Live'))status.textContent=after?'Inkplane · Live · '+after:'Inkplane · Waiting for a draft'
     return
   }
   if(!response.ok)throw Error('preview')
   const [rev,frame,assets]=await response.json()
   const next=new Map(),old=pictures
   try{
     for(const layer of frame.layers){
       const id=layer.image?.id
       if(!id||next.has(id))continue
       const saved=cache.get(id)
       next.set(id,saved && (!assets || saved.data===assets[id])?saved:await decodePicture(assets[id],next))
     }
     if(pause.textContent==='Resume')return
     pictures=next
     view.width=frame.width
     view.height=frame.height
     render(view.getContext('2d'),null,frame)
     view.hidden=false
     after=rev
     status.textContent='Inkplane · Live · '+after
     const previous=cache
     cache=next
     for(const [id,p] of previous)if(next.get(id)!==p)p.bitmap.close()
   }finally{
     pictures=old
     for(const [id,p] of next)if(cache.get(id)!==p)p.bitmap.close()
   }
 }
 async function poll(){
   try{if(!document.hidden&&pause.textContent==='Pause')await update()}
   catch{status.textContent='Inkplane · Disconnected or invalid image · Retrying'}
   setTimeout(poll,350)
 }
 poll()
})()
