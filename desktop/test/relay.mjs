// The app as the server of MCP that a program starts: lines go through it both ways, and it ends
// with either side. Usage: node relay.mjs <app>
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { mkdtempSync, rmSync } from 'node:fs'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const folder = mkdtempSync(join(tmpdir(), 'r')), socket = join(folder, 's'), long = '가'.repeat(200_000) + '\n'
const text = async (from, size) => { let all = ''; from.setEncoding('utf8'); while (all.length < size) all += (await once(from, 'data'))[0]; return all }
const server = createServer().listen(socket)
await once(server, 'listening')
const relay = async () => { const program = spawn(process.argv[2], ['--relay', socket], { stdio: ['pipe', 'pipe', 'inherit'] }); return [program, (await once(server, 'connection'))[0]] }
try {
  const [one, app] = await relay()
  one.stdin.write(long)
  assert.equal(await text(app, long.length), long)
  app.write(long)
  assert.equal(await text(one.stdout, long.length), long)
  app.end()
  assert.deepEqual(await once(one, 'exit'), [0, null])
  const [two, other] = await relay()
  other.on('end', () => other.end()).resume()
  two.stdin.end()
  assert.deepEqual(await once(two, 'exit'), [0, null])
  console.log('The app as a relay: both ways and both ends passed')
} finally { server.close(); rmSync(folder, { recursive: true }) }
process.exit()
