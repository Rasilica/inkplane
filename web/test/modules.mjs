// The modules of the window, so tests can import them.
import { copyFileSync, mkdtempSync, readdirSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { stock } from '../stock.mjs'

const app = fileURLToPath(new URL('../app/', import.meta.url)), folder = mkdtempSync(join(tmpdir(), 'inkplane-'))
for (const name of readdirSync(app)) if (name.endsWith('.js')) copyFileSync(join(app, name), join(folder, name))
writeFileSync(join(folder, 'stock.js'), stock())
writeFileSync(join(folder, 'package.json'), '{"type":"module"}')

export const load = name => import(pathToFileURL(join(folder, name + '.js')))
