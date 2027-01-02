import { newDocument, openDocument, openRecent, saveDocument, isSaving, onFile } from 'files'
import { chooseFile } from 'color'
import { attempt } from 'dom'
import { closeTab } from 'tabs'
import { offerHelpers } from 'helpers'

const post = message => window.webkit.messageHandlers.inkplane.postMessage(message)
offerHelpers(post)
const picker = panels(post, chooseFile)
window.showOpenFilePicker = picker.showOpenFilePicker
window.showSaveFilePicker = picker.showSaveFilePicker
onFile(file => picker.recent(file).catch(console.warn))

const commands = {
  open: openDocument, new: newDocument, recent: openRecent, closeTab: () => closeTab(),
  save: () => saveDocument(), saveAs: () => saveDocument(true),
}
window.inkplaneCommand = async command => {
  if (command === 'quit') {
    if (isSaving()) return 'busy'
    return window.dispatchEvent(new Event('beforeunload', { cancelable: true })) ? 'clean' : 'changed'
  }
  if (Object.hasOwn(commands, command)) await attempt(commands[command])
  return null
}

function ready() {
  if (document.body.dataset.ready !== 'yes') return
  loaded.disconnect()
  post({ op: 'ready' }).catch(console.warn)
}
const loaded = new MutationObserver(ready)
loaded.observe(document.body, { attributes: true, attributeFilter: ['data-ready'] })
ready()
