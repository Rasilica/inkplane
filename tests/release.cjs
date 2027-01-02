const assert=require('node:assert/strict')
const {readFileSync,readdirSync}=require('node:fs')
const version=readFileSync('Cargo.toml','utf8').match(/^version = "([^"]+)"/m)[1]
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
   assert.ok(data.includes('Inkplane.html')&&data.includes('Inkplane-'+version+'.zip'))
   assert.doesNotMatch(data,/docs\/(demo|editor)|img.shields.io/)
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
docs/editor-ko.webp
docs/editor.webp
docs/index.html
docs/intro.inkplane.json
docs/orbit-light.webp
docs/orbit-night.webp
docs/orbit-solar.webp
docs/orbit.inkplane.json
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
src/analysis.rs
src/bin/agent/design.rs
src/bin/agent/explore.rs
src/bin/agent/feature.rs
src/bin/agent/live.rs
src/bin/agent/mcp.rs
src/bin/agent/pages.rs
src/bin/agent/react.rs
src/bin/agent/sections.rs
src/bin/agent/starter.rs
src/bin/inkplane-agent.rs
src/blur.rs
src/color.rs
src/constraints.rs
src/glass.rs
src/glass/tests.rs
src/layout.rs
src/lib.rs
src/paint.rs
src/project.rs
src/theme.rs
src/wasm.rs
tests/agent.rs
tests/agent/explore.rs
tests/agent/feature.rs
tests/agent/pages.rs
tests/analysis.rs
tests/analysis/appearance.rs
tests/browser.cjs
tests/connect.cjs
tests/editor.rs
tests/editor/paint.rs
tests/ego-100k.mjs
tests/ego-alpha-gpu.mjs
tests/ego-alpha.mjs
tests/ego-appearance.mjs
tests/ego-assets.mjs
tests/ego-backup.mjs
tests/ego-border.mjs
tests/ego-chroma.mjs
tests/ego-compression.mjs
tests/ego-export-memory.mjs
tests/ego-eyedropper-peer.mjs
tests/ego-eyedropper.mjs
tests/ego-find.mjs
tests/ego-gallery.mjs
tests/ego-glass.mjs
tests/ego-groups.mjs
tests/ego-guard58.mjs
tests/ego-handles.mjs
tests/ego-history.mjs
tests/ego-inner.mjs
tests/ego-lab.mjs
tests/ego-library.mjs
tests/ego-liquid.mjs
tests/ego-live.mjs
tests/ego-market.mjs
tests/ego-names-peer.mjs
tests/ego-names.mjs
tests/ego-open.mjs
tests/ego-paint.mjs
tests/ego-peer.mjs
tests/ego-playback.mjs
tests/ego-radio.mjs
tests/ego-recover46.mjs
tests/ego-redraw.mjs
tests/ego-render.mjs
tests/ego-scale.mjs
tests/ego-screens.mjs
tests/ego-sdk46.mjs
tests/ego-session-history.mjs
tests/ego-size41.mjs
tests/ego-studio-plus.mjs
tests/ego-studio.mjs
tests/ego-svg-glass.mjs
tests/ego-ui41.mjs
tests/ego-vector.mjs
tests/ego-visual.mjs
tests/ego-wasm.mjs
tests/ego-workflow.mjs
tests/ego55.mjs
tests/features.cjs
tests/fig-roundtrip.sh
tests/flow.rs
tests/gallery.cjs
tests/large.cjs
tests/release.cjs
tests/scale.cjs
tests/sdk.cjs
tests/studio.cjs
tests/theme.rs
web/LUCIDE-LICENSE.txt
web/actions.js
web/assets.js
web/backup.js
web/blocks.js
web/canvas.js
web/commerce.js
web/connect.js
web/design.js
web/editor.js
web/en.json
web/find.js
web/forms.js
web/gradient.js
web/index.html
web/library.js
web/liquid.js
web/live.js
web/locale.js
web/lucide.json
web/parallel.js
web/player.js
web/plugin-sdk.js
web/presets.js
web/redraw.js
web/reuse.js
web/screens.js
web/style.css
web/svg.js
web/templates.js
web/wasm-plugin.js
web/work.js`.split('\n')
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
 for(const file of ['docs/index.html','README.md','README.ko.md']){
  const page=readFileSync(source+'/'+file,'utf8')
  assert.ok(page.includes('https://github.com/Rasilica/inkplane/releases/download/v'+version+'/Inkplane-'+version+'.zip'),file)
  assert.ok(page.includes('orbit.inkplane.json'),file)
 }
 const orbit=JSON.parse(readFileSync(source+'/docs/orbit.inkplane.json','utf8'))
 assert.ok(!orbit.assets)
 assert.deepEqual(orbit.frames.map(f=>f.layers.length),[37,37,37])
 assert.deepEqual(orbit.frames.map(f=>f.layers.filter(l=>l.jump).map(l=>l.jump)),['frame3','frame1','frame2'].map(id=>[id,id,id]))
 assert.ok(orbit.frames.every(f=>f.layers.every(l=>l.kind!=='image')))
 const intro=JSON.parse(readFileSync(source+'/docs/intro.inkplane.json','utf8'))
 assert.match(readFileSync(source+'/docs/index.html','utf8'),/href="intro\.inkplane\.json" download/)
 assert.deepEqual(intro.frames.map(f=>f.width),[1440,768,390])
 assert.ok(!intro.assets)
 for(const frame of intro.frames){
  assert.ok(frame.layers.every(l=>l.kind!=='image'&&l.x>=0&&l.y>=0&&l.x+l.w<=frame.width&&l.y+l.h<=frame.height))
  assert.ok(frame.layers.some(l=>l.kind==='text'&&l.text==='Bloom'))
  assert.ok(frame.layers.filter(l=>l.kind==='ellipse'&&l.color==='#FF6355').length>=16)
 }
 const history=run('git','log','--all','--format=%an <%ae>%n%cn <%ce>%n%B')
 check(history)
}
