const assetShelf=(()=>{
 const icons=ICON_DATA
 const themes=[
  ["#ffffff","#182039","#53627a","#4945cf","#e9eaff","#d5dbe8","#098363","#be3349","#ffffff"],
  ["#ffffff","#12372d","#47665d","#087457","#dcf6ed","#c6ded6","#087457","#b92542","#ffffff"],
  ["#171b28","#f4f6ff","#b5bdd5","#a9baff","#303955","#464e65","#52dab1","#ff8792","#11182d"]
 ]
 const aliases={"검색":"search","돋보기":"search","사용자":"user","설정":"settings","홈":"house","저장":"save","닫기":"x","삭제":"trash","편집":"pen","파일":"file","폴더":"folder","알림":"bell","다운로드":"download","공유":"share","화살표":"arrow","달력":"calendar","메일":"mail","사진":"image","하트":"heart","추가":"plus","잠금":"lock","목록":"list","메뉴":"menu","체크":"check","차트":"chart","카메라":"camera","별":"star","시계":"clock","링크":"link","전화":"phone"}
 function paths(data,color){
  const bytes=atob(data),layers=[]
  let i=0
  const coord=()=>Math.round((bytes.charCodeAt(i++)-6)*10000/240)
  while(i<bytes.length){
   const points=Array.from({length:bytes.charCodeAt(i++)},()=>[coord(),coord(),0,0])
   layers.push({kind:"path",x:0,y:0,w:48,h:48,color,stroke:4,open:true,points})
  }
  return layers
 }
 function catalog(theme){
  const preset=theme>=3?presetTools(uiPresets[theme-3]):null
  const c=preset?.c??Object.fromEntries(["bg","ink","muted","accent","soft","line","success","danger","onAccent"].map((key,i)=>[key,themes[theme][i]]))
  const {bg,ink,soft,accent}=c
  const entries=[]
  const add=(name,ko,make,kind="ui")=>entries.push({name,ko,kind,make:preset&&kind==="ui"?()=>make().map(preset.decorate):make})
  const r=(x,y,w,h,color,radius=0,shadow=0)=>({kind:"rect",x,y,w,h,color,style:{radius,shadow}})
  const t=(x,y,w,size,color,text,bold=false)=>({kind:"text",x,y,w,h:Math.ceil(size*1.3),color,text,bold,style:{font:"system-ui",fontSize:size}})
  const e=(x,y,w,h,color)=>({kind:"ellipse",x,y,w,h,color})
  const tools={add,r,t,e,c,g:8,s:preset?.s??4}
  formsPack(tools)
  blocksPack(tools)
  commercePack(tools)
  workPack(tools)
  const components=new Map(entries.map(a=>[a.name,a.make]))
  for(const [name,ko,first,second,action] of mobileScreens){
   add(name,ko,()=>{
    const section=(key,y)=>{
     const layers=components.get(key)()
     const left=Math.min(...layers.map(l=>l.x)),top=Math.min(...layers.map(l=>l.y))
     const width=Math.max(...layers.map(l=>l.x+l.w))-left
     const height=Math.max(...layers.map(l=>l.y+l.h))-top
     return [r(12,y,366,276,bg,18),...layers.map(l=>({...l,name:key,
      x:l.x-left+Math.floor((390-width)/2),y:y+l.y-top+Math.floor((276-height)/2)}))]
    }
    return [r(0,0,390,844,soft),r(20,32,24,5,accent,2),
     t(20,54,350,26,ink,name,true),...section(first,110),...section(second,402),
     r(20,734,350,58,accent,16),
     {...t(30,752,330,16,c.onAccent,action,true),style:{fontSize:16,alignText:"center"}},
     r(137,825,116,4,ink,2)]
   },"screen")
  }
  for(const [key,color] of Object.entries(c))add("Color "+key,"색상 "+key,()=>[r(0,0,96,64,color,8)],"token")
  for(const size of [11,12,14,16,18,24,32,40,56,72])add("Type "+size,"글자 "+size,()=>[t(0,0,size*4,size,ink,"Aa 01",size>=24)],"token")
  for(const n of [4,8,12,16,24,32,48,64])add("Space "+n,"간격 "+n,()=>[r(0,0,n,n,accent)],"token")
  for(const n of [2,4,8,16,24])add("Shadow "+n,"그림자 "+n,()=>[r(0,0,120,80,bg,12,n)],"token")
  for(const name of Object.keys(icons))add(name,name,()=>paths(icons[name],ink),"icon")
  for(const {mode,name,value} of library)add(name,name,()=>[mode==="color"?r(0,0,96,64,resolvedColors.get(name)):{...value}],"mine")
  return {entries,bg,soft}
 }
 const dialog=$("assetBox"),grid=$("assetGrid")
 let page=0,items
 function draw(){
  const query=$("assetSearch").value.trim().toLowerCase(),kind=$("assetKind").value
  const hits=items.entries.filter(a=>(!kind||kind===a.kind)&&(a.ko.includes(query)||a.name.toLowerCase().includes(a.kind==="icon"&&Object.hasOwn(aliases,query)?aliases[query]:query)))
  const exact=hits.findIndex(a=>a.name.toLowerCase()===query||a.ko===query||(a.kind==="icon"&&a.name===aliases[query]))
  if(exact>0)hits.unshift(...hits.splice(exact,1))
  const start=page*12
  grid.replaceChildren()
  for(const a of hits.slice(start,start+12)){
   const button=document.createElement("button"),layers=a.make()
   const x=Math.min(...layers.map(l=>l.x)),y=Math.min(...layers.map(l=>l.y))
   const w=Math.max(...layers.map(l=>l.x+l.w))-x,h=Math.max(...layers.map(l=>l.y+l.h))-y
   const place=(dx,dy)=>layers.map(l=>({...l,x:l.x-x+dx,y:l.y-y+dy,name:l.name||a.name}))
   const pad=a.kind==="icon"?18:12
   const thumb=templateThumbnail(()=>({width:w+pad*2,height:h+pad*2,background:a.kind==="icon"?items.bg:items.soft,layers:place(pad,pad)}))
   thumb.paint()
   button.append(thumb,english?a.name:a.ko)
   button.title=a.name
   const token=a.kind==="token"?a.name.split(" ")[0]:""
   const incompatible=token==="Space"?!doc.layout:!pick()||token==="Type"&&pick()?.kind!=="text"||token==="Color"&&pick()?.image
   button.disabled=$("assetApply").checked&&(!token||incompatible)
   button.onclick=()=>{
    if($("assetApply").checked){
     const l=layers[0]
     if(token==="Color")patch({color:l.color})
     if(token==="Type")styleChange("fontSize",l.style.fontSize)
     if(token==="Shadow")styleChange("shadow",l.style.shadow)
     if(token==="Space")apply({layout:{...doc.layout,gap:l.w}},-1)
     dialog.close()
     return
    }
    if(doc.layout&&layers.length>1){
     dialog.close()
     return notice('여러 레이어를 함께 넣으려면 자동 정렬을 꺼 주세요.')
    }
    const append=place(Math.max(0,Math.floor((doc.width-w)/2)),Math.max(0,Math.floor((doc.height-h)/2)))
    if(apply({append},doc.layers.length))setTool("select")
    dialog.close()
   }
   grid.append(button)
  }
  $("assetCount").textContent=(hits.length?start+1:0)+"–"+Math.min(start+12,hits.length)+" / "+hits.length
  $("assetPrev").disabled=!page
  $("assetNext").disabled=start+12>=hits.length
 }
 function reset(){page=0;draw()}
 function refresh(){items=catalog($("assetTheme").selectedIndex);reset()}
 $("assetOpen").onclick=()=>{
  $("assetApply").disabled=!pick()&&!doc.layout
  $("assetApply").checked=false
  refresh()
  dialog.showModal()
 }
 $("assetApply").onchange=()=>{
  $("assetKind").value=$("assetApply").checked?"token":""
  $("assetSearch").value=""
  reset()
 }
 dialog.onclose=()=>{if(dialog.open)return;grid.replaceChildren();items=null}
 $("assetSearch").oninput=reset
 $("assetKind").onchange=reset
 $("assetTheme").onchange=refresh
 $("assetPrev").onclick=()=>{page--;draw()}
 $("assetNext").onclick=()=>{page++;draw()}
 return {catalog}
})()
