// Prepend absolute cwd, the MCP SDK's esm/client/ directory (sdk), and an isolated ego Page (p).
const {Client}=await import(sdk+'index.js')
const {StdioClientTransport}=await import(sdk+'stdio.js')
const assert=(await import('node:assert/strict')).default
const client=new Client({name:'inkplane-preview-test',version:'1'})
const call=async(name,args)=>{
 const result=await client.callTool({name,arguments:args})
 if(result.isError)throw Error(result.content[0].text)
 return JSON.parse(result.content[0].text)
}
let revision=0
async function edit(command){
 const result=await call('inkplane_edit',{revision,command})
 revision=result.revision
 return result
}
const wait=()=>p.waitForFunction(n=>document.querySelector('dialog[open] span')?.textContent.endsWith('Live · '+n),revision,{timeout:6000})
const pixels=()=>p.evaluate(()=>document.querySelector('dialog[open] canvas').toDataURL())
await client.connect(new StdioClientTransport({
 command:cwd+'/target/release/inkplane-agent',args:['mcp','--live',cwd+'/target/Inkplane.html']
}))
try{
 await p.goto((await edit('preview')).url)
 const report=await call('inkplane_review',{revision,input:{prompt:'Dark workshop'}})
 assert.equal(report.accepted,true)
 revision=report.revision
 await wait()
 const first=await pixels()
 await edit({move:[[3,4,5,6],0,-9]})
 await wait()
 const moved=await pixels()
 assert.ok(first!==moved)
 await edit('undo')
 await wait()
 assert.ok(first===await pixels())
 await edit('redo')
 await wait()
 assert.ok(moved===await pixels())
 assert.equal(await p.evaluate(async n=>(await fetch('state?after='+n)).status,revision),204)
 await client.close()
 await p.waitForFunction(()=>document.querySelector('dialog[open] span')?.textContent.includes('Disconnected'),undefined,{timeout:6500})
 assert.ok(moved===await pixels())
 console.log('Live review, grouped movement, undo, redo and disconnect passed')
}finally{
 await client.close()
 await p.goto('about:blank')
}
