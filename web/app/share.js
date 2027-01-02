// Keeps the document of this window equal to the one in a room, over any kind of connection.
// A link is an object with send(bytes) and close() that calls onopen, onmessage and onclose.

const COLLECT = 40, FIRST_WAIT = 500, LONGEST_WAIT = 15000

/**
 * `ask` reaches the engine and `dial` makes a link. `load`, when the room has one, fetches the
 * document as { from, over, seq }; otherwise it comes over the link. `tell(event)` hears what
 * happened, and `now` is how things stand.
 */
export function share({ ask, dial, load, tell, disk = false }) {
  let link = null, inbox = [], reading = false, holding = false, again, tries = 0, over = false, collecting = 0, pending = 0, place = ''
  const now = { isOnline: false, isJoined: false, isSettled: true, canEdit: true, people: [], reason: '' }

  /** Send what a step gave, unless the connection it was made for is gone. */
  function take({ note, messages }, via, base) {
    if (via && via === link) for (const message of messages) via.send(message)
    const { events = [], ...rest } = note
    const wasAlone = !now.people.length
    Object.assign(now, rest)
    if (pending) now.isSettled = false
    for (const event of events) {
      if (event.kind === 'reload') reload()
      if (event.kind === 'joined' || event.kind === 'loaded') { tries = 0; collect() }
      if (event.kind === 'people' && wasAlone && now.people.length) here()
      tell(event, base)
    }
    tell({ kind: 'now' })
  }

  async function step(name, data) {
    const via = link, batch = pending
    try {
      const reply = await ask('share', { name, data })
      if (name === 'collect' && via === link && pending === batch) pending = 0
      take(reply, via)
    } catch (error) { broken(error, via) }
  }

  /** After an error both sides start over from what the room has. */
  function broken(error, via) {
    now.reason = error.message
    console.warn(error.message)
    if (via === link) via?.close()
  }

  async function read() {
    if (reading) return
    reading = true
    while (inbox.length && !holding) {
      const via = link, messages = inbox.splice(0)
      try { take(await ask('share_receive', { messages }), via) } catch (error) { broken(error, via) }
    }
    reading = false
  }

  async function reload() {
    if (!load) { await step('fetch'); return }
    const via = link
    holding = true
    try {
      const file = await load()
      if (via === link) take(await ask('share_load', file), via, file.from)
    } catch (error) { broken(error, via) }
    holding = false
    read()
  }

  function collect() {
    clearTimeout(collecting)
    collecting = 0
    if (now.isJoined) step('collect')
  }

  function here() { if (now.isJoined && now.people.length && place) step('here', JSON.parse(place)) }

  function open() {
    clearTimeout(again)
    inbox = []
    const mine = link = dial()
    mine.onopen = () => { if (link === mine) { now.isOnline = true; step('hello') } }
    mine.ondisk = status => {
      if (link !== mine || !disk) return
      now.saveFailed = status === 'failed'
      if (!now.saveFailed) now.written = Number(status)
      tell({ kind: 'now' })
    }
    mine.onmessage = bytes => { if (link === mine) { inbox.push(bytes); read() } }
    mine.onclose = ({ reason = '', final = false } = {}) => {
      if (link !== mine) return
      link = null
      Object.assign(now, { isOnline: false, isJoined: false, people: [], reason: reason || now.reason })
      if (over || final) { over = true; tell({ kind: 'ended', reason }); return }
      again = setTimeout(open, Math.min(LONGEST_WAIT, FIRST_WAIT * 2 ** tries++) * (1 + Math.random() / 3))
      tell({ kind: 'now' })
    }
    mine.begin?.()
  }

  return {
    now,
    // Only the local live server acknowledges the disk separately from the room.
    get isSaved() { return now.isSettled && (!disk || (!now.saveFailed && now.written >= now.seq)) },
    open,
    // Queue a send before taking an immediate recovery snapshot of this version.
    flush() { if (collecting) collect() },
    /** Something was edited here. */
    changed() {
      pending++
      now.isSettled = false
      if (now.isJoined) collecting ||= setTimeout(collect, COLLECT)
      tell({ kind: 'now' })
    },
    /** Tell the others where this person is. */
    here(state) {
      const text = JSON.stringify(state)
      if (text === place) return
      place = text
      here()
    },
    /** Try to connect at once. */
    retry() { if (!link && !over) { tries = 0; open() } },
    close() {
      over = true
      clearTimeout(again)
      clearTimeout(collecting)
      const last = link
      link = null
      last?.close()
      Object.assign(now, { isOnline: false, isJoined: false, people: [] })
    },
  }
}

/** The room in the engine of this window, for people who connect to it directly. */
export function keepRoom(ask) {
  const doors = new Map()
  const carry = ({ note, messages }) => note.to?.forEach((to, i) => doors.get(to)?.(messages[i]))
  const step = (name, data) => ask('share', { name, data })
  return {
    /** Let somebody in. `deliver` gets the messages for them. */
    async enter(member, deliver) {
      const { note: { connection } } = await step('room_enter', member)
      doors.set(connection, deliver)
      return {
        async receive(bytes) {
          const data = new Uint8Array(bytes.length + 4)
          new DataView(data.buffer).setUint32(0, connection, true)
          data.set(bytes, 4)
          carry(await step('room_receive', data))
        },
        async leave() { if (doors.delete(connection)) await step('room_leave', connection).then(carry, () => { /* the room has closed before */ }) },
      }
    },
  }
}

/** A link from this window to its own room. */
export function linkWithin(room, member) {
  const link = { async send(bytes) { try { await (await door).receive(bytes) } catch (error) { console.warn(error.message); link.close() } }, async close() { await (await door).leave(); link.onclose?.() } }
  const door = room.enter(member, bytes => link.onmessage(bytes))
  door.then(() => link.onopen())
  return link
}

export function linkSocket(url) {
  const socket = new WebSocket(url), link = { send(bytes) { if (socket.readyState === 1) socket.send(bytes) }, close() { socket.close() } }
  socket.binaryType = 'arraybuffer'
  socket.onopen = () => link.onopen()
  socket.onmessage = ({ data }) => {
    if (typeof data !== 'string') link.onmessage(new Uint8Array(data))
    else if (/^disk:(failed|[0-9]+)$/.test(data)) link.ondisk?.(data.slice(5))
  }
  // Codes from 4000 on are the server's word that coming back makes no sense.
  socket.onclose = ({ code, reason }) => link.onclose({ reason, final: code >= 4000 })
  return link
}

const CHUNK = 64 * 1024, FULL = 4 * 1024 * 1024, MOST = 512 * 1024 * 1024

/** A link over a data channel, which takes only small pieces at a time. */
export function linkChannel(channel) {
  const queue = [], early = []
  let parts = [], missing = -1
  const push = () => { while (queue.length && channel.readyState === 'open' && channel.bufferedAmount < FULL) channel.send(queue.shift()) }
  const link = {
    send(bytes) {
      queue.push(new Uint8Array(new Uint32Array([bytes.length]).buffer))
      for (let at = 0; at < bytes.length; at += CHUNK) queue.push(bytes.slice(at, at + CHUNK))
      push()
    },
    close() { channel.close() },
    /** For who listens late: what the channel did before. */
    begin() {
      if (channel.readyState === 'open') link.onopen()
      early.splice(0).forEach(bytes => link.onmessage(bytes))
      if (channel.readyState === 'closed') link.onclose({ final: true })
    },
  }
  channel.binaryType = 'arraybuffer'
  channel.bufferedAmountLowThreshold = FULL / 4
  channel.onbufferedamountlow = push
  channel.onopen = () => { link.onopen?.(); push() }
  channel.onmessage = ({ data }) => {
    if (missing < 0) {
      missing = data.byteLength === 4 ? new DataView(data).getUint32(0, true) : MOST + 1
      parts = []
      if (missing > MOST) channel.close()
    } else { parts.push(data); missing -= data.byteLength }
    if (missing !== 0) return
    const all = new Uint8Array(parts.reduce((sum, part) => sum + part.byteLength, 0))
    let at = 0
    for (const part of parts) { all.set(new Uint8Array(part), at); at += part.byteLength }
    missing = -1
    if (link.onmessage) link.onmessage(all); else early.push(all)
  }
  channel.onclose = () => link.onclose?.({ final: true })
  return link
}
