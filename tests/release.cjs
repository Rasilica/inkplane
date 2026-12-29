const assert=require('node:assert/strict')
const {readFileSync,readdirSync}=require('node:fs')
const dir=process.argv[2]||'target'
const html=readFileSync(dir+'/Inkplane.html','utf8')
const wasm=Buffer.from(html.match(/atob\('([A-Za-z0-9+/=]+)'\)/)[1],'base64')
assert.ok(WebAssembly.validate(wasm))
const {execFileSync}=require('node:child_process')
const run=(cmd,...args)=>execFileSync(cmd,args,{encoding:'utf8'}).trim()
const check=data=>{
 assert.ok(!/[\w.!#$%&'*+/=?^_{|}~-]+(?:@|%40|&#64;)[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}/i.test(data),'email in release data')
 assert.ok(!/\/(Users|Volumes|home|private\/var|tmp|root)\/|[A-Z]:\\Users\\|-----BEGIN [A-Z ]*PRIVATE KEY-----|gh[pousr]_[\w]{30,}|github[_]pat_|AKIA[A-Z0-9]{16}/i.test(data),'local path or credential pattern')
}
check(html.replace("atob('"+wasm.toString('base64')+"')",''))
check(wasm.toString('latin1'))
if(process.argv[2]){
 assert.deepEqual(readdirSync(dir).sort(),['Inkplane.html','LICENSE','README.ko.md','README.md','RUST-LIBRARY.html','THIRD-PARTY.txt'])
 for(const file of readdirSync(dir)){
  const data=readFileSync(dir+'/'+file,'utf8')
  if(file==='RUST-LIBRARY.html'){
   const original=readFileSync(run('rustc','--print','sysroot')+'/share/doc/rust/COPYRIGHT-library.html')
   assert.ok(original.equals(readFileSync(dir+'/'+file)),'modified Rust notices')
  }else if(file!=='Inkplane.html')check(data)
  if(file==='LICENSE')assert.ok(data===readFileSync('LICENSE','utf8'),'license mismatch')
  else if(file==='THIRD-PARTY.txt')for(const name of ['serde_json','memchr','Unicode License','zmij'])assert.ok(data.toLowerCase().includes(name.toLowerCase()),name)
  else if(file==='RUST-LIBRARY.html')assert.ok(data.includes('The Rust Standard Library'))
  else if(file.startsWith('README')){
   assert.ok(data.includes('Inkplane.html')&&data.includes('0.2.0-beta.2'))
   assert.doesNotMatch(data,/docs\/demo|img.shields.io/)
  }else assert.ok(data===readFileSync('target/Inkplane.html','utf8'),'editor mismatch')
 }
}

// New public files require explicit review before packaging.
if(process.argv[3]){
 const source=process.argv[3]
 const approved=`.gitignore
Cargo.lock
Cargo.toml
LICENSE
README.ko.md
README.md
build.sh
candidate.sh
docs/benchmark.ko.md
docs/demo.gif
docs/index.html
fig/.gitignore
fig/Cargo.lock
fig/Cargo.toml
fig/src/assets.rs
fig/src/export.rs
fig/src/main.rs
fig/src/media.rs
package.sh
sdk/Headline.plugin.json
sdk/README.md
sdk/coral.rs
src/blur.rs
src/layout.rs
src/lib.rs
src/project.rs
src/wasm.rs
tests/browser.cjs
tests/connect.cjs
tests/editor.rs
tests/ego-100k.mjs
tests/ego-guard58.mjs
tests/ego-library.mjs
tests/ego-market.mjs
tests/ego-peer.mjs
tests/ego-recover46.mjs
tests/ego-scale.mjs
tests/ego-sdk46.mjs
tests/ego-size41.mjs
tests/ego-ui41.mjs
tests/ego-wasm.mjs
tests/ego55.mjs
tests/features.cjs
tests/fig-roundtrip.sh
tests/gallery.cjs
tests/large.cjs
tests/release.cjs
tests/scale.cjs
tests/sdk.cjs
tests/studio.cjs
web/actions.js
web/backup.js
web/canvas.js
web/connect.js
web/design.js
web/editor.js
web/en.json
web/index.html
web/library.js
web/locale.js
web/parallel.js
web/player.js
web/plugin-sdk.js
web/reuse.js
web/style.css
web/svg.js
web/templates.js
web/wasm-plugin.js`.split('\n')
 const tracked=run('git','ls-files','-z').split('\0').slice(0,-1)
 const entries=readdirSync(source,{recursive:true,withFileTypes:true})
 assert.ok(entries.every(e=>e.isDirectory()||e.isFile())&&entries.filter(e=>e.isFile()).length===approved.length,'unexpected source entries')
 assert.ok(JSON.stringify(tracked)===JSON.stringify(approved),'review source file list')
 for(const file of approved){
  assert.ok(require('node:fs').lstatSync(file).isFile()&&require('node:fs').lstatSync(source+'/'+file).isFile(),'source must be a regular file')
  const bytes=readFileSync(source+'/'+file)
  assert.ok(bytes.equals(readFileSync(file)),'source mismatch')
  check(bytes.toString('latin1'))
 }
 const history=run('git','log','--all','--format=%an <%ae>%n%cn <%ce>%n%B')
 check(history)
}
