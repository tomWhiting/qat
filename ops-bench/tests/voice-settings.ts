import { inputLevel } from '../ui/private-voice.ts'
import { chooseVoice, validRack } from '../ui/voice-settings.ts'
function check(test: boolean) {
  if (!test) throw Error('unexpected speech setting')
}
check(inputLevel(new ArrayBuffer(1280)) === 0)
const frame = new DataView(new ArrayBuffer(12))
frame.setFloat32(0, Number.NaN, true)
frame.setFloat32(4, -.08, true)
check(inputLevel(frame.buffer) > .4 && inputLevel(frame.buffer) < .6)
frame.setFloat32(8, 1, true)
check(inputLevel(frame.buffer) === 1)
const local = { localService: true, voiceURI: 'local', lang: 'en-AU' }
const remote = { ...local, localService: false, voiceURI: 'remote' }
check(chooseVoice([remote, local], '', 'en') === local)
check(!chooseVoice([remote, local], 'remote', 'en'))
check(!chooseVoice([local], 'lost', 'en'))
check(chooseVoice([local], 'local', 'fr') === local)
const rack = {
  words: ['small', 'base'],
  live: 'small',
  loading: null,
  runtime: 'cpu',
  refused_model: null,
  canSwitch: false,
}
check(validRack(rack))
for (
  const change of [
    { live: 42 },
    { live: 'unknown' },
    { words: ['small', 'bad\nname'] },
    { words: Array.from({ length: 129 }, (_, i) => i ? String(i) : 'small') },
    { words: ['small', 'small'] },
    { words: [] },
    { canSwitch: 'yes' },
    { loading: 42 },
    { words: ['a'.repeat(500)] },
  ]
) check(!validRack({ ...rack, ...change }))
