// The modules of the sandbox as one classic script, so a worker without an origin can start it.
import { readFileSync } from 'node:fs'

const read = name => readFileSync(new URL('sandbox/' + name, import.meta.url), 'utf8')
// Each one only needs those before it.
const ORDER = ['world', 'values', 'nodes', 'scene', 'text', 'parts', 'shared', 'figma', 'say', 'run']

function wrapped(name) {
  const offers = []
  const code = read(name + '.js')
    .replace(/^import \{([^}]*)\} from '\.\/(\w+)\.js'$/gm, 'const {$1} = $$$2')
    .replace(/^import '\.\/\w+\.js'$/gm, '')
    .replace(/^export ((?:async )?(?:function\*?|const) )([\w$]+)/gm, (_, kind, one) => { offers.push(one); return kind + one })
  if (/^(import|export) /m.test(code)) throw Error(`sandbox/${name}.js: an import or export of a kind that is not known here`)
  return `const $${name} = (() => {\n${code}\nreturn {${offers}}\n})()`
}

export const sandbox = () => ({ runtime: '"use strict"\n{\n' + ORDER.map(wrapped).join('\n') + '\n}', frame: read('frame.html') })
