// Hold the destination steady until the final phrase or an explicit stop.
globalThis.dictation = function ($, save, notify) {
  const Recognition = globalThis.SpeechRecognition || globalThis.webkitSpeechRecognition
  let active
  const input = $('text')
  function done(rec, msg) {
    if (rec !== active) return
    active = null
    $('mic').ariaPressed = 'false'
    $('mic').ariaLabel = $('mic').title = 'Dictate'
    $('interim').hidden = true
    save()
    if (msg) notify(msg)
  }
  function stop() {
    $('voice').hidden = true
    if (!active) return
    const rec = active
    done(rec)
    rec.abort()
  }
  $('mic').onclick = () => {
    if (active) {
      $('interim').textContent = 'Finishing…'
      active.stop()
      return
    }
    $('voice').hidden = !$('voice').hidden
    $('startVoice').hidden = !Recognition
    $('voice').querySelector('p').textContent = Recognition
      ? 'Your browser may send audio to its speech provider. You can edit the transcript before posting.'
      : 'Use system dictation in the comment field. Browser speech is unavailable here.'
  }
  $('dismissVoice').onclick = () => {
    stop()
    input.focus()
  }
  $('startVoice').onclick = () => {
    $('voice').hidden = true
    input.focus()
    const rec = active = new Recognition()
    rec.continuous = rec.interimResults = true
    rec.lang = navigator.language
    $('mic').ariaPressed = 'true'
    $('mic').ariaLabel = $('mic').title = 'Stop dictation'
    $('interim').hidden = false
    $('interim').textContent = 'Starting…'
    save()
    rec.onstart = () => {
      if (active === rec) $('interim').textContent = 'Listening…'
    }
    rec.onresult = (e) => {
      if (active !== rec) return
      let interim = ''
      for (let i = e.resultIndex; i < e.results.length; i++) {
        const phrase = e.results[i][0].transcript
        if (!e.results[i].isFinal) {
          interim += phrase
          continue
        }
        const left = input.value.slice(0, input.selectionStart)
        input.setRangeText(
          (/\S$/.test(left) && /^\S/.test(phrase) ? ' ' : '') + phrase,
          input.selectionStart,
          input.selectionEnd,
          'end',
        )
        save()
      }
      $('interim').textContent = interim || 'Listening…'
    }
    rec.onend = () => done(rec)
    rec.onerror = (e) => done(rec, 'Dictation unavailable · ' + e.error + ' · Try system dictation')
    try {
      rec.start()
    } catch {
      done(rec, 'Could not start dictation')
    }
  }
  return {
    stop,
    get listening() {
      return !!active
    },
  }
}
