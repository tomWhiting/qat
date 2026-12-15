// The microphone and any optional stills belong to one private take.
// Only edited text and public design targets can cross into a room post.
import { privateVoice, type VoiceFinal } from './private-voice.ts'
import { frames } from './frames.ts'
import { type GlyphName, setIconAction } from './glyph.ts'
import type { Target } from './collection.ts'
import type { Cue } from './steps.ts'
import { browserSpeech, engine, labels, narration, type Phase, press } from './narration.ts'

type Span = { text: string; start_ms: number; end_ms: number; confidence: number }
type Word = { text: string; at: number; span?: Span }
export type LiveCue = { target: Target; text: string; partial: string }
type Point = Evidence & { target: Target; text?: string; advanced?: boolean }
type Evidence = {
  at: number
  image?: string
  words: Word[]
  unplaced?: Word[]
  // Provisional words left when a take ended before confirming them.
  unconfirmed?: string[]
  // Heard by browser speech. Audio may have left this device.
  browser?: true
}
const evidence = new WeakMap<Target, Evidence[]>()
const captionLimit = 4096

function ms(n: unknown): n is number {
  return typeof n === 'number' && Number.isSafeInteger(n) && n >= 0 && n <= 600_000
}
function valid(span: unknown): span is Span {
  if (!span || typeof span !== 'object') return false
  const s = span as Partial<Span>
  return typeof s.text === 'string' && !!s.text.trim() && ms(s.start_ms) && ms(s.end_ms) &&
    s.start_ms <= s.end_ms && typeof s.confidence === 'number' &&
    s.confidence >= 0 && s.confidence <= 1
}

// Voicecore's private wire reports decoder-relative word edges. Estimate
// the window origin from its length and inference delay, retaining both
// original edges. When timings are missing, never invent word offsets.
export function wordsAt(final: VoiceFinal, received: number): Word[] {
  const { audio_ms, infer_ms, spans } = final
  const end = ms(infer_ms) ? received - infer_ms : received
  if (
    ms(audio_ms) && ms(infer_ms) && Array.isArray(spans) && spans.length <= 2048 &&
    spans.every(valid) && spans.map((s) => s.text).join(' ').trim() === final.text.trim()
  ) {
    return spans.map((span) => ({ at: end - audio_ms + span.start_ms, text: span.text, span }))
  }
  return [{ text: final.text.trim(), at: end }]
}

// Assign each final exactly once. Keyboard edits replace the visible caption,
// never the private words, and no later paint replays the old transcription.
export class Transcript {
  readonly points: Point[] = []
  private readonly page: Target
  private readonly space: number
  private pending: { point: Point; text: string } | undefined
  private previous = ''
  private lastPartial = ''
  private chars = 0
  private readonly browser: boolean

  constructor(page: Target, space: number, browser = false) {
    this.page = page
    this.space = space
    this.browser = browser
  }

  mark(target: Target, at: number): boolean {
    if (this.points.length >= this.space) return false
    this.points.push({ target, at, words: [] })
    return true
  }

  next(at: number): boolean {
    if (this.points.length >= this.space) return false
    // Callouts and their private evidence are keyed by object identity.
    const target = structuredClone(this.points.at(-1)?.target ?? this.page)
    this.points.push({ target, at, words: [], advanced: true })
    return true
  }

  get waiting() {
    return !!this.pending
  }

  private general() {
    if (this.points[0]?.target !== this.page) {
      if (this.points.length >= this.space) return
      this.points.unshift({ target: this.page, at: 0, words: [] })
    }
    return this.points[0]
  }

  rows(): LiveCue[] {
    return this.points.map((point) => ({
      target: point.target,
      text: point.text ?? '',
      partial: [
        ...(point.unconfirmed ?? []),
        ...(this.pending?.point === point ? [this.pending.text] : []),
      ].join(' '),
    }))
  }

  edit(index: number, text: string) {
    const point = this.points[index]
    if (!point || text.length > captionLimit) return false
    point.text = text
    return true
  }

  interim(value: string): boolean {
    const text = value.trim()
    // No utterance ID on the wire. Ignore exact repeats for preview only.
    // A second identical final is still a real occurrence.
    if (text === (this.pending?.text ?? '') || text.length > 65536) return false
    if (text && !this.browser && (text === this.previous || text === this.lastPartial)) return false
    if (text) {
      const point = this.pending?.point ?? this.points.at(-1) ?? this.general()
      if (!point) return false
      this.pending = { point, text }
    } else {
      this.pending = undefined
      this.removeEmptyPage()
    }
    return true
  }

  disconnect() {
    this.interim('')
    this.previous = this.lastPartial = ''
  }

  // Keep the provisional phrase where it appeared instead of discarding it.
  // It never becomes caption text without the reviewer's edit.
  hold(): boolean {
    const pending = this.pending
    this.pending = undefined
    this.previous = this.lastPartial = ''
    if (!pending) return false
    this.chars += pending.text.length
    ;(pending.point.unconfirmed ??= []).push(pending.text)
    return true
  }

  get full() {
    return this.chars >= 32 * captionLimit
  }

  private removeEmptyPage() {
    const first = this.points[0]
    if (first?.target === this.page && first.text === undefined && !first.unconfirmed) {
      this.points.shift()
    }
  }

  settle(
    final: VoiceFinal,
    received: number,
    stopped?: number,
    insert?: Host['insert'],
  ): string | undefined {
    const incoming = wordsAt(final, received)
    const pending = this.pending?.point
    this.lastPartial = this.pending?.text ?? ''
    this.pending = undefined
    // Edits can keep freeing caption space. Bound the separate original
    // history too, retaining the crossing final (one bounded wire message).
    const limit = 32 * captionLimit
    if (this.chars > limit) return 'Speech history full · review the retained words'
    this.previous = final.text.trim()
    this.chars += final.text.length
    const first = this.points.find((p) => p.target !== this.page)
    const groups = new Map<Point, Word[]>()
    for (const word of incoming) {
      // Without edges keep the phrase where it first appeared. A timed
      // word straddling the first click goes with that click.
      // A final may arrive after the microphone was stopped and a manual
      // mark added. None of the drained speech belongs to that new mark.
      const duration = word.span ? word.span.end_ms - word.span.start_ms : 0
      const end = Math.min(word.at + duration, stopped ?? Infinity)
      const at = Math.min(word.at, end)
      const point = !word.span && pending
        ? pending
        : !first || end < first.at
        ? this.general()
        : this.points.findLast((p) => p.at <= at && p.target !== this.page) ?? first
      if (!point) {
        // No spare row for speech preceding the first click. Keep this
        // final together and explicitly unassigned in private Review.
        if (first) (first.unplaced ??= []).push(...incoming)
        return 'Walk full · check the unplaced words in Review'
      }
      const group = groups.get(point) ?? []
      group.push(word)
      groups.set(point, group)
    }
    let warning = this.chars > limit ? 'Speech history full · review the retained words' : undefined
    for (const [point, words] of groups) {
      const old = point.text ?? ''
      const phrase = words.map((w) => w.text).join(' ')
      // The host can replace a selection even in a full caption. Commit
      // the new value only after checking it, then render via preview.
      const replacement = insert?.(point.target, old, phrase)
      const text = replacement ?? old + (old && !/\s$/.test(old) ? ' ' : '') + phrase
      if (text.length <= captionLimit) {
        point.words.push(...words)
        point.text = text
      } else {
        if (replacement === undefined && this.continueAt(point, phrase, words)) continue
        point.words.push(...words)
        point.text = old
        warning = 'Caption full · check the original words in Review'
      }
    }
    this.removeEmptyPage()
    return warning
  }

  private continueAt(point: Point, phrase: string, words: Word[]) {
    // Keep an incoming phrase together when possible. Split unusually long
    // finals at scalar boundaries, without inventing timing for fragments.
    const reuse = !point.text
    const parts: string[] = []
    while (phrase.length) {
      if (this.points.length + parts.length >= this.space + Number(reuse)) return false
      const cut = /[\uDC00-\uDFFF]/.test(phrase.charAt(captionLimit))
        ? captionLimit - 1
        : captionLimit
      parts.push(phrase.slice(0, cut))
      phrase = phrase.slice(cut)
    }
    if (reuse) {
      point.text = parts.shift()!
      point.words.push(...words)
    }
    const extra = parts.map((text, i) => ({
      target: structuredClone(point.target),
      at: point.at,
      text,
      words: !reuse && !i ? words : [],
    }))
    this.points.splice(this.points.indexOf(point) + 1, 0, ...extra)
    return true
  }

  result() {
    const targets: Target[] = [], cues: Cue[] = []
    for (const point of this.points) {
      const { target, at, text, words, image, advanced, unplaced, unconfirmed } = point
      if ((target === this.page || advanced) && text === undefined && !unplaced && !unconfirmed) {
        continue
      }
      targets.push(target)
      cues.push({ text: text ?? (advanced ? '' : target.label) })
      evidence.set(target, [{
        at,
        ...(image ? { image } : {}),
        words,
        ...(unplaced ? { unplaced } : {}),
        ...(unconfirmed ? { unconfirmed } : {}),
        ...(this.browser && (words.length || unplaced || unconfirmed) ? { browser: true as const } : {}),
      }])
    }
    return { targets, cues }
  }
}

export function carryEvidence(before: Target[], after: Target[], map: number[]) {
  const held = before.map((t) => evidence.get(t) ?? [])
  after.forEach((t, i) => evidence.set(t, held.flatMap((list, j) => map[j] === i ? list : [])))
}

export function showEvidence(view: HTMLElement, targets: Target[]) {
  targets.forEach((target, i) => {
    const row = view.children[i]
    if (!row) return
    for (const item of evidence.get(target) ?? []) {
      const detail = document.createElement('details')
      const title = document.createElement('summary')
      const timed = item.words.filter((w) => w.span)
      title.textContent = (item.at / 1000).toFixed(2) + ' s · ' +
        (item.browser ? 'Browser speech · no word timing' : 'Private') +
        (item.image ? ' · Snapshot' : '') +
        (item.unplaced ? ' · Unplaced words' : '') +
        (item.unconfirmed ? ' · Unconfirmed words' : '') +
        (timed.length ? ' · ' + timed.length + ' timed words' : '')
      detail.append(title)
      if (item.unplaced) {
        const held = document.createElement('p')
        held.textContent = 'No room for an introduction. Unassigned speech · ' +
          item.unplaced.map((word) => word.text).join(' ')
        detail.append(held)
      }
      if (item.unconfirmed) {
        const held = document.createElement('p')
        held.textContent = 'Dictation ended before these words were confirmed · ' +
          item.unconfirmed.join(' ')
        detail.append(held)
      }
      if (item.image) {
        const image = document.createElement('img')
        image.alt = 'Private tab snapshot at ' + target.label
        image.src = item.image
        image.style.maxWidth = '100%'
        detail.append(image)
      }
      const copy = document.createElement('small')
      copy.textContent = 'Only in this tab until reload. ' +
        (item.browser ? 'Audio may have gone to the browser speech provider. ' : '') +
        'Original words and approximate positions. ' +
        item.words.map((w) =>
          w.span
            ? w.text + ' ≈' + (Math.max(0, w.at) / 1000).toFixed(2) + 's'
            : w.text + ' (phrase only)'
        ).join(' · ')
      detail.append(copy)
      row.append(detail)
    }
  })
}

type Host = {
  insert?(target: Target, original: string, words: string): string | undefined
  preview(rows: readonly LiveCue[]): void
  redraw(): void
  notify(message: string): void
  end(targets: Target[], cues: Cue[]): void
}
export function capture(host: Host) {
  const get = (id: string) => document.getElementById(id) as HTMLButtonElement
  const rail = get('walkCapture'), status = get('walkStatus'), mic = get('walkStart')
  const stateLabel = get('walkState'), advance = get('walkNext')
  const micLabel = Array.from(mic.childNodes).find((n) => n.nodeType === Node.TEXT_NODE)
  const screen = get('walkScreen'), point = get('walkPoint'), pause = get('walkPause')
  const stop = get('walkStop'), discard = get('walkCancel')
  const port = document.documentElement.dataset.voicecorePort
  // Configured local speech wins. Browser speech is a choice only without it.
  const Engine = engine(globalThis)
  const choice = narration(port, !!Engine)
  rail.dataset.source = choice.kind
  let phase: Phase = 'idle', reason = ''
  let script: Transcript | undefined
  let start = 0
  let active = false, paused = false, pointing = false, draining = false
  let recording: ReturnType<typeof privateVoice> | undefined, live = false
  let stopped: number | undefined
  let screenId = 0, still: HTMLVideoElement | undefined
  let ring: ReturnType<typeof frames> | undefined
  let timeout = 0
  const now = () => performance.now() - start
  function preview() {
    host.preview(script?.rows() ?? [])
  }
  function action(button: HTMLButtonElement, icon: GlyphName, label: string) {
    if (button.dataset.icon === icon && button.title === label) return
    const shortcut = button.getAttribute('aria-keyshortcuts')
    setIconAction(button, { id: button.id, icon, label, ...(shortcut ? { shortcut } : {}) })
    button.title = label
  }
  function paint(hint = '') {
    rail.hidden = !active
    if (!active) {
      status.textContent = ''
      stateLabel.textContent = ''
      rail.dataset.mic = 'off'
      rail.style.removeProperty('--input-level')
      return
    }
    const points = script?.points ?? []
    const name = points.at(-1)?.target.label ?? 'Click in the design'
    const waiting = draining || stopped !== undefined
    const mode = paused || !recording ? 'off' : waiting ? 'waiting' : live ? 'listening' : 'opening'
    const text = labels(choice, phase, reason)
    const state = paused
      ? 'Paused'
      : mode === 'off'
      ? text.state
      : mode === 'waiting'
      ? 'Waiting for words…'
      : mode === 'opening'
      ? 'Opening mic…'
      : 'Listening'
    rail.dataset.mic = mode
    if (mode !== 'listening') rail.style.removeProperty('--input-level')
    stateLabel.textContent = state
    stateLabel.title = !paused && (!recording || choice.kind === 'browser') ? text.title : state
    // A failure or disclosure stays until the reviewer acts on it.
    const note = paused || draining ? '' : text.note
    status.toggleAttribute('data-warning', !!hint || !!note)
    status.textContent = [note, hint].filter(Boolean).join(' · ') ||
      state + ' · ' + (points.length ? points.length + ' · ' : '') + name
    mic.hidden = text.hidden || paused || draining
    // Keep focus on the same control while a final phrase drains.
    mic.ariaDisabled = String(stopped !== undefined)
    mic.ariaPressed = String(!!recording)
    const label = choice.kind === 'browser' ? text.mic : recording ? 'Stop mic' : 'Start local mic'
    if (micLabel) micLabel.textContent = label
    action(mic, 'mic', recording ? label : label + ' · ' + stateLabel.title)
    screen.hidden = !navigator.mediaDevices?.getDisplayMedia || paused || draining
    screen.ariaPressed = String(!!still)
    action(
      screen,
      still ? 'snapshotStop' : 'snapshot',
      still ? 'Stop snapshots' : 'Take private snapshots automatically from a chosen tab',
    )
    advance.disabled = paused || draining
    action(advance, 'walkNext', 'Next step · ' + (points.at(-1)?.target.label ?? 'whole page'))
    action(pause, paused ? 'resume' : 'pause', paused ? 'Resume capture' : 'Pause capture')
    pause.ariaPressed = String(paused)
    pause.ariaDisabled = String(draining || (paused && !!recording))
    stop.disabled = draining
    point.disabled = paused || draining
    point.ariaPressed = String(pointing)
    action(
      point,
      pointing ? 'interact' : 'select',
      pointing ? 'Resume interactive clicks' : 'Point without activating · Shift-drag to draw',
    )
  }
  function releaseScreen() {
    screenId++
    ring?.stop()
    ring = undefined
    const stream = still?.srcObject
    still = undefined
    if (stream && stream instanceof MediaStream) stream.getTracks().forEach((t) => t.stop())
  }
  screen.onclick = async () => {
    if (!active || paused || draining) return
    if (still) {
      releaseScreen()
      return paint()
    }
    const token = ++screenId
    try {
      const stream = await navigator.mediaDevices.getDisplayMedia({ video: true, audio: false })
      const track = stream.getVideoTracks()[0]
      if (token !== screenId || !track || track.getSettings().displaySurface !== 'browser') {
        stream.getTracks().forEach((t) => t.stop())
        if (token === screenId) host.notify('Choose a browser tab for private snapshots')
        return
      }
      const video = document.createElement('video')
      still = video
      video.muted = true
      video.srcObject = stream
      track.onended = () => {
        if (still === video) {
          releaseScreen()
          paint()
        }
      }
      await video.play()
      if (token !== screenId || still !== video) return
      if (track.readyState !== 'live' || track.getSettings().displaySurface !== 'browser') {
        releaseScreen()
        return paint('Snapshots off')
      }
      ring = frames(video, now, () => host.notify('Could not capture this frame'))
      paint()
    } catch {
      if (token === screenId) {
        releaseScreen()
        paint('Snapshots off')
      }
    }
  }
  function add(target?: Target) {
    if (!active || paused || draining || !script) return
    const added = target ? script.mark(target, now()) : script.next(now())
    if (!added) return host.notify('Walk full · review these marks first')
    const item = script.points.at(-1)!
    const image = ring?.snapshot(item.at)
    if (image) item.image = image
    preview()
    paint()
    host.redraw()
  }
  function next() {
    add()
  }
  advance.onclick = next
  rail.addEventListener('keydown', (event) => {
    if (event.isComposing || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) {
      return
    }
    if (!(event.target instanceof HTMLButtonElement)) return
    const buttons = Array.from(
      rail.querySelectorAll<HTMLButtonElement>('button:not([hidden]):enabled'),
    )
    const index = buttons.indexOf(event.target)
    if (index < 0) return
    const destination = event.key === 'Home'
      ? 0
      : event.key === 'End'
      ? buttons.length - 1
      : event.key === 'ArrowLeft'
      ? (index + buttons.length - 1) % buttons.length
      : event.key === 'ArrowRight'
      ? (index + 1) % buttons.length
      : -1
    if (destination < 0) return
    event.preventDefault()
    event.stopPropagation()
    buttons[destination]?.focus({ preventScroll: true })
  })

  function finish(keep: boolean) {
    if (!active) return
    active = false
    clearTimeout(timeout)
    releaseScreen()
    const old = recording
    recording = undefined
    old?.abort()
    paint()
    const { targets, cues } = keep && script ? script.result() : { targets: [], cues: [] }
    script = undefined
    preview()
    host.end(targets, cues)
  }
  function review() {
    if (!active || draining) return
    releaseScreen()
    draining = true
    paint()
    host.redraw()
    if (recording) recording.stop()
    else finish(true)
  }
  stop.onclick = review
  discard.onclick = () => finish(false)
  point.onclick = () => {
    pointing = !pointing
    paint()
    host.redraw()
  }
  function suspend() {
    if (!active || paused || draining) return
    const returnFocus = rail.contains(document.activeElement)
    paused = true
    if (phase === 'consent') phase = 'idle'
    releaseScreen()
    paint()
    if (returnFocus) pause.focus({ preventScroll: true })
    host.redraw()
    // Drain already spoken words before a second take can open.
    recording?.stop()
  }
  pause.onclick = () => {
    if (draining || (paused && recording)) return
    if (!paused) return suspend()
    paused = false
    paint()
    host.redraw()
    if (live) mic.click()
  }
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) suspend()
  })
  globalThis.addEventListener('pagehide', () => finish(false))
  globalThis.addEventListener('beforeunload', (event) => {
    if (active && (script?.points.length || recording)) event.preventDefault()
  })
  function startBrowser() {
    if (!Engine || !script) return
    live = false
    stopped = undefined
    const attempt = browserSpeech(Engine, script, navigator.language, {
      now,
      stopped: () => stopped,
      ...(host.insert ? { insert: host.insert } : {}),
      started() {
        if (recording !== attempt) return
        live = true
        phase = 'listening'
        paint()
      },
      update({ changed, warning }) {
        if (recording !== attempt) return
        if (changed) {
          preview()
          paint()
          host.redraw()
        }
        if (warning) {
          host.notify(warning)
          review()
        }
      },
      ended(failure) {
        if (recording !== attempt) return
        recording = undefined
        stopped = undefined
        // Never restart on resume. Another take needs the choice again.
        live = false
        phase = failure ? 'failed' : 'idle'
        reason = failure ?? ''
        if (failure) host.notify(failure)
        if (draining) return finish(true)
        preview()
        paint()
        host.redraw()
      },
    })
    recording = attempt
    phase = 'opening'
    paint()
  }
  // A held Enter produces several clicks with detail 0. Only a new
  // press may accept the disclosure or stop a recording.
  mic.onkeydown = (event) => {
    if (event.key === 'Enter' && event.repeat) event.preventDefault()
  }
  mic.onclick = (event) => {
    if (!active || paused || draining || stopped !== undefined) return
    if (!recording && script?.full) {
      host.notify('Speech history full · review the retained words')
      return
    }
    if (choice.kind === 'browser') {
      const step = press(phase, event.detail)
      if (step === 'disclose') phase = 'consent'
      else if (step === 'start') {
        try {
          startBrowser()
        } catch {
          recording = undefined
          phase = 'failed'
          reason = 'Could not start browser dictation'
        }
      } else if (step === 'stop' && recording) {
        live = false
        stopped = now()
        recording.stop()
      }
      return paint()
    }
    if (!port) return
    if (recording) {
      live = false
      stopped = now()
      paint()
      recording.stop()
      return
    }
    live = false
    try {
      const attempt = privateVoice(port, () => {}, () => {
        if (recording !== attempt) return
        live = true
        paint()
      }, (error) => {
        if (recording !== attempt) return
        recording = undefined
        stopped = undefined
        if (error) {
          live = false
          script?.hold()
          host.notify(error)
        }
        if (draining) finish(true)
        else {
          script?.disconnect()
          preview()
          paint()
          host.redraw()
        }
      }, (final) => {
        if (recording !== attempt || !script) return
        const count = script.points.length
        const waiting = script.waiting
        const warning = script.settle(final, now(), stopped, host.insert)
        preview()
        if (waiting || script.points.length !== count) paint()
        if (script.points.length !== count) host.redraw()
        if (warning) {
          host.notify(warning)
          review()
        }
      }, (partial, accepted) => {
        if (recording !== attempt || paused || draining || stopped !== undefined || !script) return
        const count = script.points.length
        const waiting = script.waiting
        if (!script.interim(partial)) return
        accepted(script.waiting)
        preview()
        if (script.waiting !== waiting || script.points.length !== count) paint()
        if (script.points.length !== count) host.redraw()
      }, (level) => {
        if (recording !== attempt || rail.dataset.mic !== 'listening') return
        rail.style.setProperty('--input-level', String(level))
      })
      recording = attempt
      paint()
    } catch {
      host.notify('Could not open Voicecore')
    }
  }
  return {
    get active() {
      return active
    },
    get taking() {
      return active && !paused && !draining
    },
    get pointing() {
      return this.taking && pointing
    },
    get targets() {
      return script?.points.map((p) => p.target) ?? []
    },
    edit(index: number, value: string) {
      if (!active || !script) return
      if (!script.edit(index, value)) host.notify('Check the step and caption length')
      preview()
    },
    begin(space: number, page: Target) {
      if (active) return
      script = new Transcript(page, space, choice.kind === 'browser')
      stopped = undefined
      phase = 'idle'
      reason = ''
      active = true
      paused =
        draining =
        pointing =
        live =
          false
      start = performance.now()
      timeout = globalThis.setTimeout(review, 600_000)
      preview()
      paint()
      host.redraw()
      if (choice.kind === 'none') point.focus()
      else mic.focus()
    },
    mark(target: Target) {
      add(target)
    },
    next,
    suspend,
  }
}
