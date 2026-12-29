// The editor and the offline Node.js authoring API use the same allowlist.
function createPlugin(name,set){
 if(typeof name!=='string'||!name.trim()||name.length>48||!set||typeof set!=='object'||
    Array.isArray(set)||!Object.keys(set).length)throw Error('Invalid plugin')
 const limits={stroke:128,opacity:100,shadow:64,blur:64}
 for(const [key,value] of Object.entries(set)){
  if(key==='font'&&['system-ui','sans-serif','serif','monospace'].includes(value))continue
  if(key==='alignText'&&['left','center','right'].includes(value))continue
  if(key==='fontSize'&&Number.isInteger(value)&&value>=1&&value<=1024)continue
  if(key==='leading'&&Number.isInteger(value)&&value>=50&&value<=300)continue
  if(key==='tracking'&&Number.isInteger(value)&&Math.abs(value)<=100)continue
  if(key==='rotation'&&Number.isInteger(value)&&Math.abs(value)<=360)continue
  if((key==='flipX'||key==='flipY')&&typeof value==='boolean')continue
  if((key==='color'||key==='gradient')&&typeof value==='string'&&/^#[a-f0-9]{6}$/i.test(value))continue
  if(Object.hasOwn(limits,key)&&Number.isInteger(value)&&value>=0&&value<=limits[key])continue
  throw Error('Invalid plugin property')
 }
 return {version:1,name,set:{...set}}
}
if(typeof module!=='undefined')module.exports={createPlugin}
