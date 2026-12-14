import { type SessionReport, speechEvents } from './private-voice.ts'
import type { Sample } from './speech-timing.ts'

// Only the latest walkthrough attempt, never copied into a draft or preference.
function timingView() {
  const view = document.createElement('details')
  view.id = 'walkTiming'
  const summary = document.createElement('summary')
  summary.textContent = 'First walkthrough words'
  const state = document.createElement('p')
  state.textContent = 'Start the walkthrough mic to measure the first accepted preview.'
  const times = document.createElement('dl')
  const limit = document.createElement('p')
  limit.textContent =
    'This tab only. The first block can include silence. Service and transport time cannot be separated. The frame callback runs before paint.'
  view.append(summary, state, times, limit)
  const format = (ms: number | undefined) =>
    ms === undefined ? 'Unknown' : ms < 1 ? '<1 ms' : Math.round(ms).toLocaleString() + ' ms'
  function interval(key: string, label: string, ms: number | undefined) {
    const name = document.createElement('dt'), value = document.createElement('dd')
    name.textContent = label
    value.dataset.interval = key
    value.textContent = format(ms)
    times.append(name, value)
  }
  speechEvents.addEventListener('preview', (event) => {
    const sample = (event as CustomEvent<Sample>).detail
    view.dataset.state = sample.state
    times.replaceChildren()
    state.textContent = {
      waiting: 'Waiting for the first accepted preview.',
      empty: 'No preview accepted during this attempt.',
      interrupted: 'Preview changed or stopped before the frame callback.',
      scheduled: 'Preview accepted. Waiting for a frame.',
      frame: 'Accepted preview to next frame callback · ' + format(sample.toFrame),
    }[sample.state]
    // Keep table construction off the path to the first scheduled frame.
    if (sample.state !== 'frame' && sample.state !== 'interrupted') return
    interval('stream', 'First audio sent → preview event', sample.stream)
    interval('notice', 'Speech-start notice → same event', sample.notice)
    interval('dispatch', 'Event → handler', sample.dispatch)
    interval('accept', 'Handler → accepted text', sample.accept)
    interval('present', 'Accepted text → caption updated', sample.present)
    interval('frame', 'Caption updated → frame callback', sample.frame)
  })
  return view
}

// Preferences are local. A requested model is never evidence of a completed load.
type Rack = {
  words: string[]
  live: string
  loading: string | null
  refused_model: string | null
  runtime: string
  canSwitch: boolean
}
function name(value: unknown): value is string {
  return typeof value === 'string' && value.length > 0 && value.length <= 160 &&
    value.trim() === value && !/\p{Cc}/u.test(value)
}
export function validRack(value: unknown): value is Rack {
  if (!value || typeof value !== 'object') return false
  const r = value as Rack
  return Array.isArray(r.words) && r.words.length > 0 && r.words.length <= 128 &&
    r.words.every(name) &&
    new Set(r.words).size === r.words.length && r.words.includes(r.live) && name(r.runtime) &&
    (r.loading === null || name(r.loading)) &&
    (r.refused_model === null || name(r.refused_model)) && typeof r.canSwitch === 'boolean'
}

export function chooseVoice<T extends { localService: boolean; voiceURI: string; lang: string }>(
  voices: T[],
  uri: string,
  language: string,
): T | undefined {
  return voices.find((v) =>
    v.localService &&
    (uri ? v.voiceURI === uri : !language || v.lang.toLowerCase().split('-')[0] === language)
  )
}
export type ReadingOptions = { uri: string; rate: number }

export function voiceSettings(
  parent: HTMLElement,
  stored: (key: string) => unknown,
  remember: (key: string, data: unknown) => void,
  busy: () => boolean,
  models: string,
) {
  const panel = document.createElement('details')
  panel.id = 'speechSettings'
  const header = document.createElement('summary')
  header.textContent = 'Voice and transcription'
  panel.append(header)
  const port = document.documentElement.dataset.voicecorePort
  const saved = stored('readingVoice'), speed = stored('readingRate')
  const rates = [0.6, 0.8, 1, 1.2, 1.5, 1.75, 2]
  const settings: ReadingOptions = {
    uri: typeof saved === 'string' ? saved : '',
    rate: typeof speed === 'number' && rates.includes(speed) ? speed : 1,
  }
  function row(label: string, control: HTMLElement) {
    const line = document.createElement('label')
    line.className = 'row'
    line.append(label, control)
    panel.append(line)
  }
  const voice = document.createElement('select')
  voice.id = 'readingVoice'
  row('Read aloud on this device', voice)
  const rate = document.createElement('select')
  rate.id = 'readingRate'
  for (const n of rates) rate.add(new Option(n + '×', String(n)))
  rate.value = String(settings.rate)
  row('Reading speed', rate)
  rate.onchange = () => {
    settings.rate = Number(rate.value)
    remember('readingRate', settings.rate)
  }
  voice.onchange = () => {
    settings.uri = voice.value
    remember('readingVoice', settings.uri)
  }
  const fill = () => {
    const local = (globalThis.speechSynthesis?.getVoices() ?? []).filter((v) => v.localService)
    voice.replaceChildren(
      new Option(local.length ? 'Automatic · local' : 'No local voices ready', ''),
    )
    for (const v of local) voice.add(new Option(v.name + ' · ' + v.lang, v.voiceURI))
    if (settings.uri && !local.some((v) => v.voiceURI === settings.uri)) {
      voice.add(new Option('Saved voice unavailable', settings.uri))
    }
    voice.value = settings.uri
  }
  globalThis.speechSynthesis?.addEventListener?.('voiceschanged', fill)
  const meter = document.createElement('input')
  meter.type = 'checkbox'
  meter.checked = stored('inputMeter') !== false
  function metering() {
    document.body.toggleAttribute('data-no-meter', !meter.checked)
  }
  metering()
  meter.onchange = () => {
    metering()
    remember('inputMeter', meter.checked)
  }
  if (port) row('Show microphone level', meter)
  const source = document.createElement('p')
  source.textContent = port
    ? 'Walkthroughs use local Voicecore · ' + port + '. Other dictation uses browser speech.'
    : 'Browser dictation · local Voicecore is off.'
  panel.append(source)
  if (port) {
    const session = document.createElement('p')
    session.id = 'voiceSession'
    session.hidden = true
    panel.append(session, timingView())
    speechEvents.addEventListener('session', (event) => {
      const { model, runtime, latency } = (event as CustomEvent<SessionReport>).detail
      session.hidden = false
      session.textContent = 'Last session · ' + model + (runtime ? ' · ' + runtime : '') +
        (latency !== undefined ? ' · ' + latency + ' ms from speech-end notice to final words' : '')
    })
  }
  const status = document.createElement('output'), model = document.createElement('select')
  const check = document.createElement('button'), apply = document.createElement('button')
  check.id = 'checkModels'
  apply.id = 'switchModel'
  check.type = apply.type = 'button'
  check.textContent = 'Check models'
  apply.textContent = 'Switch for all sessions'
  model.id = 'wordsModel'
  model.ariaLabel = 'Transcription model'
  model.hidden = apply.hidden = true
  status.id = 'modelStatus'
  const controls = document.createElement('div')
  controls.className = 'row'
  controls.append(check, model, apply)
  if (port) panel.append(status, controls)
  let snapshot: Rack | undefined
  function allowed() {
    const value = snapshot
    apply.disabled = !value?.canSwitch || !!value.loading || busy() || model.value === value.live ||
      !value.words.includes(model.value)
  }
  model.onchange = allowed
  async function load(request?: string) {
    if (check.disabled) return
    if (request && (!snapshot?.canSwitch || busy() || !snapshot.words.includes(request))) return
    check.disabled = true
    model.disabled = apply.disabled = true
    status.textContent = request ? 'Requesting ' + request + '…' : 'Checking local recogniser…'
    try {
      const response = await fetch(models, {
        ...(request
          ? {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ words: request }),
          }
          : {}),
        signal: AbortSignal.timeout(5000),
        redirect: 'error',
        cache: 'no-store',
      })
      if (!response.ok) {
        status.textContent = response.status === 501
          ? 'Fixed recogniser · model list unavailable'
          : response.status === 409
          ? 'Switch refused · check current model'
          : response.status === 404
          ? 'Model controls unavailable on this room server'
          : 'Model status unavailable · check again'
        snapshot = undefined
        return
      }
      const result: unknown = await response.json()
      if (!validRack(result)) throw Error()
      snapshot = result
      model.replaceChildren(...result.words.map((w) => new Option(w, w)))
      model.value = result.loading ?? result.live
      status.textContent = 'Active · ' + result.live + ' · ' + result.runtime +
        (result.loading
          ? ' · Loading ' + result.loading + ' · check again'
          : result.refused_model
          ? ' · Refused ' + result.refused_model
          : request && result.live !== request
          ? ' · Request accepted · check again'
          : '') +
        (!result.canSwitch ? ' · Operator managed' : '')
    } catch {
      snapshot = undefined
      status.textContent = 'Model status unknown · check again'
    } finally {
      check.disabled = false
      model.hidden = !snapshot
      model.disabled = !snapshot?.canSwitch || !!snapshot.loading
      apply.hidden = !snapshot?.canSwitch
      allowed()
    }
  }
  check.onclick = () => void load()
  apply.onclick = () => {
    if (!apply.disabled) void load(model.value)
  }
  panel.ontoggle = () => {
    if (panel.open) {
      fill()
      allowed()
    }
  }
  parent.append(panel)
  return settings
}
