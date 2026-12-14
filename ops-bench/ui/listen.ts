import { chooseVoice, type ReadingOptions } from './voice-settings.ts'
import { glyph } from './glyph.ts'

const cue = 'review-speech'

// A citation can split a phrase over several text nodes. CSS highlights use
// a separate range, leaving the user's selection and linked words untouched.
function highlight(p: HTMLElement, text: string, event?: SpeechSynthesisEvent) {
  if (!globalThis.CSS?.highlights || !globalThis.Highlight) return
  if (p.textContent !== text) {
    CSS.highlights.delete(cue)
    return
  }
  const range = p.ownerDocument.createRange()
  range.selectNodeContents(p)
  if (event) {
    const { charIndex: start, charLength: length } = event
    const end = start + length
    if (
      Number.isInteger(start) && Number.isInteger(length) && start >= 0 && length > 0 &&
      end <= text.length
    ) {
      const walker = p.ownerDocument.createTreeWalker(p, NodeFilter.SHOW_TEXT)
      let base = 0
      for (
        let node = walker.nextNode() as Text | null;
        node;
        node = walker.nextNode() as Text | null
      ) {
        const next = base + node.length
        if (base <= start && start < next) range.setStart(node, start - base)
        if (end <= next) {
          range.setEnd(node, end - base)
          break
        }
        base = next
      }
    }
  }
  CSS.highlights.set(cue, new Highlight(range))
}

export function listen(
  root: HTMLElement,
  notify: (s: string) => void,
  settings?: ReadingOptions,
): { stop: () => void } {
  let active: HTMLButtonElement | undefined
  let utterance: SpeechSynthesisUtterance | undefined

  function display(button: HTMLButtonElement, playing: boolean) {
    button.innerHTML = glyph(playing ? 'stop' : 'listen')
    button.ariaPressed = String(playing)
    button.title = button.ariaLabel = playing
      ? 'Stop reading'
      : button.dataset.listen === 'draft'
      ? 'Read draft aloud'
      : 'Read comment aloud'
  }
  function finish() {
    if (active) display(active, false)
    active = undefined
    utterance = undefined
    globalThis.CSS?.highlights?.delete(cue)
  }
  function stop() {
    if (!active) return
    // The browser can deliver error or end events synchronously during cancel.
    finish()
    speechSynthesis.cancel()
  }
  root.addEventListener('click', (e) => {
    if (!(e.target instanceof Element)) return
    const button = e.target.closest<HTMLButtonElement>('button[data-listen]')
    if (!button || !root.contains(button)) return
    if (button === active) return stop()
    stop()
    const draft = button.dataset.listen === 'draft'
    const p = draft
      ? null
      : button.dataset.listen === 'step'
      ? root.querySelector<HTMLElement>('#narrative')
      : button.closest('article')?.querySelector('p')
    const text = draft ? root.querySelector<HTMLTextAreaElement>('#text')?.value : p?.textContent
    if (!text?.trim()) return notify('Nothing to read yet')
    const synth = globalThis.speechSynthesis
    if (!synth || !globalThis.SpeechSynthesisUtterance) {
      return notify('Speech unavailable in this browser')
    }
    // Never fall back to the browser default. It may be a remote voice.
    const language = root.ownerDocument.documentElement.lang.toLowerCase().split('-')[0]
    const voice = chooseVoice(synth.getVoices(), settings?.uri ?? '', language ?? '')
    if (!voice) return notify('No local voice ready for this language. Load a voice and try again.')
    const next = new SpeechSynthesisUtterance(text)
    next.rate = settings?.rate ?? 1
    next.voice = voice
    next.lang = voice.lang
    active = button
    utterance = next
    display(button, true)
    next.onstart = () => {
      if (utterance === next && p) highlight(p, text)
    }
    next.onboundary = (event) => {
      if (utterance === next && p) highlight(p, text, event)
    }
    next.onend = () => {
      if (utterance === next) finish()
    }
    function failed() {
      if (utterance !== next) return
      finish()
      notify('Could not read aloud with this local voice')
    }
    next.onerror = failed
    try {
      synth.speak(next)
    } catch {
      failed()
    }
  })
  return { stop }
}
