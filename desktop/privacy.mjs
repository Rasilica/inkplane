// Check each outgoing commit, including files deleted before the final snapshot.
import { execFileSync } from 'node:child_process'
const git = (...args) => execFileSync('git', args, { encoding: 'utf8', maxBuffer: 64 << 20 })
const stop = reason => { console.error('Release stopped: ' + reason); process.exit(1) }
const email = /[\w.+-]+@[\w.-]+\.[a-z]{2,}/i
const local = /\/(?:Users|Volumes|home)\/|-----BEGIN [\w ]*PRIVATE KEY-----/i
const blocked = /(?:^|\/)(?:\.env(?:\..*)?|AGENTS\.md|.*\.(?:db|sqlite3?|fig|inkplane|part|key|pem|p12|dmg|log|bak))$/i
if (git('status', '--porcelain')) stop('commit or isolate local changes before signing')
git('merge-base', '--is-ancestor', 'origin/main', 'HEAD')
for (const id of git('rev-list', 'origin/main..HEAD').trim().split('\n').filter(Boolean)) {
  const metadata = git('show', '-s', '--format=%an%n%ae%n%cn%n%ce%n%B', id)
  const reason = id.slice(0, 10)
  if (email.test(metadata) || local.test(metadata)) stop('review commit metadata ' + reason)
  const diff = ['diff', '--no-ext-diff', '--no-textconv', '--no-renames', id + '^', id]
  if (git(...diff, '--name-only', '--diff-filter=AMT', '-z').split('\0').some(f => blocked.test(f) || email.test(f))) stop('review filenames ' + reason)
  for (const line of git(...diff, '-U0').split('\n')) {
    if (line.startsWith('+') && (email.test(line) || local.test(line))) stop('review added text ' + reason)
  }
}
