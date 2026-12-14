// A recording is identified by its raw bytes, not by the port, the
// generated HTML revision or the name of the file it came from.
const preferences = new Set([
  'author',
  'theme',
  'accent',
  'motion',
  'readingRate',
  'readingVoice',
  'inputMeter',
])
const storage = 'bench.room.v1.'

export function roomScope(url: URL) {
  const { pathname, href } = url
  const recording = /^\/r\/([a-f0-9]{64})\/$/.exec(pathname)?.[1]
  if (!recording && pathname !== '/') throw Error('Invalid review room address')
  const prefix = recording ? storage + 'record.' + recording + '.' : storage
  function accepts(key: string) {
    return recording ? key === 'E' : /^[A-E]$/.test(key)
  }
  return {
    recording,
    accepts,
    events: pathname + 'events',
    messages: pathname + 'messages',
    models: pathname + 'voice-models',
    design(key: string, version: string) {
      if (!accepts(key) || !/^[a-f0-9]{64}$/.test(version)) throw Error('Invalid room revision')
      return pathname + 'design/' + key + '/' + version
    },
    // Default to private scope for every new kind of saved work. Web
    // Locks use the exact same key as the record they serialize.
    key(name: string) {
      return (preferences.has(name) ? storage : prefix) + name
    },
    link(hash: string) {
      const destination = new URL(href)
      destination.hash = hash
      return destination.href
    },
    // Local occurrence and walk origin are deliberately absent from the
    // shared link. Accept old untagged entries only in the ordinary room.
    save(state: object | null) {
      return recording && state ? { ...state, recording } : state
    },
    recall(state: unknown) {
      if (!state || typeof state !== 'object' || Array.isArray(state)) return null
      if ('recording' in state) return recording && state.recording === recording ? state : null
      return recording ? null : state
    },
  }
}
