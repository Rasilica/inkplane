// The parts and templates of the first editor are plain scripts that share their names.
// Together they become one module.
import { readFileSync } from 'node:fs'

const read = name => readFileSync(new URL(name + '.js', import.meta.url), 'utf8')

export function stock() {
  const scripts = ['forms', 'blocks', 'commerce', 'work', 'screens', 'presets', 'plugin-sdk', 'wasm-plugin', 'templates'].map(read).join('\n')
    .replace(/^for\(const \[name\] of uiPresets\).*$/m, '')
    .replace(/^function templateThumbnail[^]*$/m, '')
    // The engine draws every gradient by itself.
    .replace(/typeof globalThis\.CanvasRenderingContext2D\?\.[\w.]+ === 'function'/, 'true')
  const looks = read('design').match(/^const glassPresets=\{[^]*?^\}$|^const (?:border|inner)Default=.*$/gm).join('\n')
  return `${looks}\n${scripts}\nexport { formsPack, blocksPack, commercePack, workPack, mobileScreens, uiPresets, presetTools, createPlugin, wasmPlugin, templates }`
}
