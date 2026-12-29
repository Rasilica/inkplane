const assert=require('node:assert/strict')
const {readFileSync,readdirSync}=require('node:fs')
const dir=process.argv[2]||'target'
const html=readFileSync(dir+'/Inkplane.html','utf8')
const wasm=Buffer.from(html.match(/atob\('([A-Za-z0-9+/=]+)'\)/)[1],'base64')
assert.ok(WebAssembly.validate(wasm))
const check=data=>assert.ok(!/\/(Users|Volumes|home|private\/var|tmp|root)\/|[A-Z]:\\Users\\|-----BEGIN [A-Z ]*PRIVATE KEY-----|gh[pousr]_[\w]{30,}|github_pat_|AKIA[A-Z0-9]{16}/i.test(data),'local path or credential pattern')
check(html.replace("atob('"+wasm.toString('base64')+"')",''))
check(wasm.toString('latin1'))
if(process.argv[2]){
 assert.deepEqual(readdirSync(dir).sort(),['Inkplane.html','LICENSE','README.ko.md','README.md','RUST-LIBRARY.html','THIRD-PARTY.txt'])
 for(const file of readdirSync(dir)){
  const data=readFileSync(dir+'/'+file,'utf8')
  if(file!=='Inkplane.html')check(data)
  if(file==='LICENSE')assert.equal(data,readFileSync('LICENSE','utf8'))
  else if(file==='THIRD-PARTY.txt')for(const name of ['serde_json','memchr','Unicode License','zmij'])assert.ok(data.toLowerCase().includes(name.toLowerCase()),name)
  else if(file==='RUST-LIBRARY.html')assert.ok(data.includes('The Rust Standard Library'))
  else if(file.startsWith('README')){
   assert.ok(data.includes('Inkplane.html')&&data.includes('0.2.0-beta.2'))
   assert.doesNotMatch(data,/docs\/demo|img.shields.io/)
  }else assert.equal(data,readFileSync('target/Inkplane.html','utf8'))
 }
}
