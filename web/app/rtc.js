// Wait for the local addresses before sending a complete description without a relay.
export function gathered(peer) {
  if (peer.iceGatheringState === 'complete') return Promise.resolve()
  return new Promise(resolve => {
    const timer = setTimeout(done, 4000)
    function done() {
      clearTimeout(timer)
      peer.removeEventListener('icegatheringstatechange', check)
      resolve()
    }
    function check() { if (peer.iceGatheringState === 'complete') done() }
    peer.addEventListener('icegatheringstatechange', check)
  })
}
