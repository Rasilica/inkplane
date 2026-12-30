if(!(await p.url()).includes('/inkplane/target/'))throw Error('local QA only')
console.log(await p.evaluate(async()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)}
 const board=templates.find(([name])=>name==='Glass Lab')[1]()
 const glass=board.layers.find(l=>l.style?.glass)
 const rect={kind:'rect',x:2,y:4,w:12,h:18,color:'#ff0000',stroke:0}
 const label={...rect,kind:'text',text:'A<&',x:32,w:60}
 const frame={...board,layers:[...board.layers,rect,label]}
 check(apply({open:frame},[]),'open')
 const before=JSON.stringify(doc),old=download,ask=window.confirm
 try{
  let consent=false,prompts=0,file
  window.confirm=()=>{prompts++;return consent}
  download=(blob,ext)=>{check(ext==='.svg','extension');file=blob}
  await $('svgOut').onclick()
  check(prompts===1&&!file,'must ask before flattening')
  consent=true
  await $('svgOut').onclick()
  check(prompts===2&&file?.type==='image/svg+xml','SVG download')
  const xml=new DOMParser().parseFromString(await file.text(),'image/svg+xml')
  const image=xml.querySelector('image')
  check(xml.querySelectorAll('image').length===1&&xml.documentElement.lastElementChild.previousElementSibling.localName==='rect'&&xml.documentElement.lastElementChild.textContent===label.text,'vector suffix')
  const img=new Image()
  img.src=image.getAttribute('href')
  check(img.src.startsWith('data:image/png;base64,'),'embedded PNG')
  await img.decode()
  const canvas=document.createElement('canvas')
  canvas.width=board.width;canvas.height=board.height
  const c=canvas.getContext('2d',{willReadFrequently:true})
  const count=board.layers.findIndex(l=>l.name==='Frosted caption / Number')
  check(xml.documentElement.children.length===1+frame.layers.length-count,'preserve all simple layers')
  render(c,null,doc,null,count)
  const pixels=()=>c.getImageData(0,0,board.width,board.height).data
  const expected=pixels()
  c.clearRect(0,0,board.width,board.height)
  c.drawImage(img,0,0)
  check(pixels().every((v,i)=>v===expected[i]),'glass pixels')
  check(JSON.stringify(doc)===before,'document changed')
  file=null
  const title=$('title'),name=title.value
  const pending=$('svgOut').onclick()
  title.value='Renamed'
  await pending
  title.value=name
  check(!file&&!$('svgOut').disabled,'stale download')
  check(apply({open:{...board,layers:[{...rect,hidden:true,style:glass.style},rect]}},[]),'hidden')
  file=null
  await $('svgOut').onclick()
  check(prompts===3&&file&&!(await file.text()).includes('<image'),'hidden effect')
  return {pixels:expected.length/4,prompts}
 }finally{download=old;window.confirm=ask}
}))
