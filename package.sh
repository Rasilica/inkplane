#!/bin/sh
set -eu
cd "$(dirname "$0")"
sh build.sh
work=$(mktemp -d target/package.XXXXXXXX)
trap 'rm -rf "$work"' EXIT
cp LICENSE target/Inkplane.html "$work/"
# Keep the offline guides independent of repository images and badge servers.
for guide in README.md README.ko.md; do
 sed '/^<details id="poster-demo">$/,/^<\/details>$/d; /^<p align="center">$/,/^<\/p>$/d; /^!\[/d' "$guide" > "$work/$guide"
done
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$work/RUST-LIBRARY.html"
name=$(node --input-type=module - "$work" <<'JS'
import {execFileSync} from 'node:child_process'
import {readFileSync,writeFileSync} from 'node:fs'
import {dirname} from 'node:path'
const {packages,resolve}=JSON.parse(execFileSync('cargo',['metadata','--locked','--offline','--format-version','1']))
let notices='Third-party notices for Inkplane (including build dependencies)\n'
for(const p of packages){
 if(p.id===resolve.root){
  console.log('Inkplane-'+p.version)
  continue
 }
 if(!['MIT','MIT OR Apache-2.0','Unlicense OR MIT','(MIT OR Apache-2.0) AND Unicode-3.0'].includes(p.license))throw Error('Review license for '+p.name)
 notices+='\n'+p.name+' '+p.version+'\n'
 const read=file=>readFileSync(dirname(p.manifest_path)+'/'+file,'utf8')+'\n'
 notices+=read('LICENSE-MIT')
 if(p.license.includes('Unicode'))notices+=read('LICENSE-UNICODE')
}
writeFileSync(process.argv[2]+'/THIRD-PARTY.txt',notices)
JS
)
(cd "$work" && zip -Xq "$name.zip" LICENSE Inkplane.html README.ko.md README.md THIRD-PARTY.txt RUST-LIBRARY.html)
unzip -q "$work/$name.zip" -d "$work/배포 검사"
node tests/release.cjs "$work/배포 검사"
mv "$work/$name.zip" target/
(cd target && shasum -a 256 "$name.zip" > "$name.zip.sha256" && shasum -a 256 -c "$name.zip.sha256")
