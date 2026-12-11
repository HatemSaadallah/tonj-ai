/**
 * Studio-grade acoustic card game sound effects using the Web Audio API.
 * Zero external audio files — all sounds are synthesized with shaped envelopes,
 * 1/f pink-noise paper textures, resonant acoustic partials, and a shared
 * master bus with gentle dynamics compression so rapid overlapping plays stay
 * warm, crisp, and clip-free.
 *
 * AudioContext requires a user gesture; we initialize it lazily on the first
 * pointer/click/touch/key gesture to avoid browser autoplay console warnings.
 */

const MUTE_STORAGE_KEY = 'tonj_muted';
const MASTER_VOLUME = 0.9;
const FOUNDATION_COMBO_WINDOW_MS = 2500;
const FOUNDATION_COMBO_SEMITONES = [0, 2, 4, 7, 9, 12] as const;

interface AudioBus {
  ac: AudioContext;
  out: GainNode;
  pinkBuffer: AudioBuffer;
}

let ctx: AudioContext | null = null;
let masterGain: GainNode | null = null;
let cachedPinkBuffer: AudioBuffer | null = null;

function readStoredMute(): boolean {
  try {
    return localStorage.getItem(MUTE_STORAGE_KEY) === '1';
  } catch {
    // Storage can be blocked (private mode, sandboxed iframes); default to sound on.
    return false;
  }
}

let muted = readStoredMute();

function createPinkNoiseBuffer(ac: AudioContext, durationSec = 2): AudioBuffer {
  const len = Math.max(1, Math.floor(ac.sampleRate * durationSec));
  const buf = ac.createBuffer(1, len, ac.sampleRate);
  const data = buf.getChannelData(0);

  // Paul Kellet's economy 1/f pinking filter: natural cardstock & linen warmth
  // without the harsh high-frequency fizz of raw white noise.
  let b0 = 0;
  let b1 = 0;
  let b2 = 0;
  let peak = 0;

  for (let i = 0; i < len; i++) {
    const white = Math.random() * 2 - 1;
    b0 = 0.99765 * b0 + white * 0.099046;
    b1 = 0.963 * b1 + white * 0.2965164;
    b2 = 0.57 * b2 + white * 1.0526913;
    const sample = b0 + b1 + b2 + white * 0.1848;
    data[i] = sample;
    const abs = Math.abs(sample);
    if (abs > peak) peak = abs;
  }

  const norm = peak > 0 ? 0.9 / peak : 1;
  for (let i = 0; i < len; i++) {
    data[i] *= norm;
  }

  return buf;
}

function initAudioGraph(): void {
  if (ctx || typeof AudioContext === 'undefined') return;
  const ac = new AudioContext();
  const bus = ac.createGain();
  bus.gain.value = muted ? 0.0001 : MASTER_VOLUME;

  const compressor = ac.createDynamicsCompressor();
  compressor.threshold.value = -14;
  compressor.knee.value = 16;
  compressor.ratio.value = 4;
  compressor.attack.value = 0.003;
  compressor.release.value = 0.12;

  bus.connect(compressor);
  compressor.connect(ac.destination);

  ctx = ac;
  masterGain = bus;
  cachedPinkBuffer = createPinkNoiseBuffer(ac, 2);
}

function setupUnlock(): void {
  if (typeof document === 'undefined') return;
  const unlock = () => {
    initAudioGraph();
    if (ctx && ctx.state === 'suspended') {
      ctx.resume().catch(() => {});
    }
  };
  (['pointerdown', 'click', 'keydown', 'touchstart'] as const).forEach((ev) =>
    document.addEventListener(ev, unlock, { once: true, passive: true, capture: true }),
  );
}
setupUnlock();

export function isMuted(): boolean {
  return muted;
}

/** Mute or unmute all sound effects; the choice is remembered across visits. */
export function setMuted(value: boolean): void {
  muted = value;
  if (ctx && masterGain) {
    const now = ctx.currentTime;
    masterGain.gain.cancelScheduledValues(now);
    masterGain.gain.setTargetAtTime(value ? 0.0001 : MASTER_VOLUME, now, 0.015);
  }
  try {
    if (value) {
      localStorage.setItem(MUTE_STORAGE_KEY, '1');
    } else {
      localStorage.removeItem(MUTE_STORAGE_KEY);
    }
  } catch {
    // Storage blocked: the setting still applies for this page view.
  }
}

function getBus(): AudioBus | null {
  if (muted || !ctx || !masterGain || !cachedPinkBuffer) return null;
  if (ctx.state === 'suspended') ctx.resume().catch(() => {});
  return { ac: ctx, out: masterGain, pinkBuffer: cachedPinkBuffer };
}

/* ---- low-level synthesis primitives ---- */

/** Subtle organic micro-variation (±spread, default ±4%) so repeats feel physical. */
function vary(value: number, spread = 0.04): number {
  return value * (1 + (Math.random() * 2 - 1) * spread);
}

function randomNoiseOffset(buffer: AudioBuffer, duration: number): number {
  const maxOffset = Math.max(0, buffer.duration - duration - 0.04);
  return maxOffset > 0 ? Math.random() * maxOffset : 0;
}

/** Silent start, linear rise to `peak` over `attack`, exponential fade to silence at `end`. */
function envelope(
  param: AudioParam,
  start: number,
  attack: number,
  peak: number,
  end: number,
): void {
  param.setValueAtTime(0.0001, start);
  param.linearRampToValueAtTime(peak, start + attack);
  param.exponentialRampToValueAtTime(0.0001, end);
}

interface FilteredNoiseOptions {
  startTime: number;
  duration: number;
  attack: number;
  peakGain: number;
  filterType: BiquadFilterType;
  freqStart: number;
  freqMid?: number;
  freqEnd?: number;
  q?: number;
  softCapHz?: number;
}

function playFilteredNoise(bus: AudioBus, opts: FilteredNoiseOptions): void {
  const { ac, out, pinkBuffer } = bus;
  const {
    startTime,
    duration,
    attack,
    peakGain,
    filterType,
    freqStart,
    freqMid,
    freqEnd,
    q = 1.2,
    softCapHz,
  } = opts;

  const src = ac.createBufferSource();
  src.buffer = pinkBuffer;

  const filter = ac.createBiquadFilter();
  filter.type = filterType;
  filter.Q.value = q;
  filter.frequency.setValueAtTime(freqStart, startTime);

  if (freqMid !== undefined && freqEnd !== undefined) {
    filter.frequency.exponentialRampToValueAtTime(freqMid, startTime + duration * 0.45);
    filter.frequency.exponentialRampToValueAtTime(freqEnd, startTime + duration);
  } else if (freqEnd !== undefined) {
    filter.frequency.exponentialRampToValueAtTime(freqEnd, startTime + duration);
  }

  const gain = ac.createGain();
  envelope(gain.gain, startTime, Math.min(attack, duration * 0.5), peakGain, startTime + duration);

  src.connect(filter);
  if (softCapHz !== undefined) {
    const cap = ac.createBiquadFilter();
    cap.type = 'lowpass';
    cap.frequency.value = softCapHz;
    cap.Q.value = 0.6;
    filter.connect(cap);
    cap.connect(gain);
  } else {
    filter.connect(gain);
  }
  gain.connect(out);

  const offset = randomNoiseOffset(pinkBuffer, duration + 0.02);
  src.start(startTime, offset, duration + 0.015);
  src.stop(startTime + duration + 0.015);
}

interface PitchDropOptions {
  startTime: number;
  duration: number;
  attack: number;
  peakGain: number;
  freqStart: number;
  freqEnd: number;
}

function playPitchDrop(bus: AudioBus, opts: PitchDropOptions): void {
  const { ac, out } = bus;
  const {
    startTime,
    duration,
    attack,
    peakGain,
    freqStart,
    freqEnd,
  } = opts;

  const osc = ac.createOscillator();
  osc.frequency.setValueAtTime(freqStart, startTime);
  osc.frequency.exponentialRampToValueAtTime(Math.max(20, freqEnd), startTime + duration);

  const gain = ac.createGain();
  envelope(gain.gain, startTime, Math.min(attack, duration * 0.4), peakGain, startTime + duration);

  osc.connect(gain);
  gain.connect(out);

  osc.start(startTime);
  osc.stop(startTime + duration + 0.015);
}

interface AcousticNoteOptions {
  startTime: number;
  freq: number;
  duration: number;
  volume: number;
  attack?: number;
  warmth?: number;
  shimmer?: number;
}

/**
 * Warm marimba / celesta / harp harmonic voice:
 * pure fundamental + soft 2nd & 3rd acoustic overtones with faster overtone decay.
 */
function playAcousticNote(bus: AudioBus, opts: AcousticNoteOptions): void {
  const { ac, out } = bus;
  const {
    startTime,
    freq,
    duration,
    volume,
    attack = 0.005,
    warmth = 0.24,
    shimmer = 0.075,
  } = opts;

  const partials: ReadonlyArray<{ ratio: number; level: number; decayScale: number }> = [
    { ratio: 1, level: 1, decayScale: 1 },
    { ratio: 2, level: warmth, decayScale: 0.56 },
    { ratio: 3, level: shimmer, decayScale: 0.32 },
  ];

  for (const part of partials) {
    if (part.level <= 0) continue;
    const partFreq = freq * part.ratio;
    if (partFreq > ac.sampleRate * 0.42) continue;

    const partDur = Math.max(0.035, duration * part.decayScale);
    const osc = ac.createOscillator();
    osc.type = 'sine';
    osc.frequency.setValueAtTime(partFreq, startTime);

    const gain = ac.createGain();
    const partAttack = Math.min(attack, partDur * 0.35);
    envelope(gain.gain, startTime, partAttack, volume * part.level, startTime + partDur);

    osc.connect(gain);
    gain.connect(out);

    osc.start(startTime);
    osc.stop(startTime + partDur + 0.015);
  }
}

/* ---- subtle combo & cadence state ---- */

let lastFoundationMs = 0;
let foundationCombo = 0;
let tickAlternator = false;

/* ---- public sound effects ---- */

/** Crisp card snap onto felt: 24ms shaped cardstock transient + woody felt thump. */
export function playCardPlace(): void {
  const bus = getBus();
  if (!bus) return;
  const now = bus.ac.currentTime;

  // Crisp 24ms shaped pink-noise cardstock snap
  playFilteredNoise(bus, {
    startTime: now,
    duration: vary(0.024),
    attack: 0.002,
    peakGain: vary(0.42),
    filterType: 'bandpass',
    freqStart: vary(2200),
    freqEnd: vary(1650),
    q: 1.35,
    softCapHz: 6200,
  });

  // Soft woody felt table thump (150Hz -> 72Hz over 48ms)
  playPitchDrop(bus, {
    startTime: now + 0.0015,
    duration: vary(0.048),
    attack: 0.0025,
    peakGain: vary(0.28),
    freqStart: vary(150),
    freqEnd: vary(72),
  });
}

/** Delicate crisp linen paper flick + tiny warm woody click. */
export function playCardFlip(): void {
  const bus = getBus();
  if (!bus) return;
  const now = bus.ac.currentTime;

  // 18ms high-passed linen paper brush (capped gently to avoid digital hiss)
  playFilteredNoise(bus, {
    startTime: now,
    duration: vary(0.018),
    attack: 0.002,
    peakGain: vary(0.24),
    filterType: 'highpass',
    freqStart: vary(2500),
    q: 0.85,
    softCapHz: 6800,
  });

  // Tiny warm woody fingertip click
  playPitchDrop(bus, {
    startTime: now + 0.001,
    duration: vary(0.016),
    attack: 0.0015,
    peakGain: vary(0.085),
    freqStart: vary(660),
    freqEnd: vary(310),
  });
}

/** Smooth card slide off deck: 85ms bell-enveloped sweeping bandpass linen glide. */
export function playCardDraw(): void {
  const bus = getBus();
  if (!bus) return;
  const now = bus.ac.currentTime;
  const dur = vary(0.085);

  // Sweeping bandpass (900Hz -> 2600Hz -> 1200Hz) with smooth bell attack
  playFilteredNoise(bus, {
    startTime: now,
    duration: dur,
    attack: dur * 0.32,
    peakGain: vary(0.28),
    filterType: 'bandpass',
    freqStart: vary(900),
    freqMid: vary(2600),
    freqEnd: vary(1200),
    q: 1.75,
    softCapHz: 5200,
  });

  // Feather-light trailing edge release off the top of the deck
  playFilteredNoise(bus, {
    startTime: now + dur * 0.68,
    duration: 0.016,
    attack: 0.002,
    peakGain: vary(0.075),
    filterType: 'bandpass',
    freqStart: vary(2400),
    q: 1.5,
    softCapHz: 5800,
  });
}

/** Soft cushioned felt pat: 115Hz->55Hz warm thud + gentle 650Hz low-pass brush. */
export function playCardDiscard(): void {
  const bus = getBus();
  if (!bus) return;
  const now = bus.ac.currentTime;

  // Warm cushioned felt thud
  playPitchDrop(bus, {
    startTime: now,
    duration: vary(0.058),
    attack: 0.004,
    peakGain: vary(0.3),
    freqStart: vary(115),
    freqEnd: vary(55),
  });

  // Gentle 650Hz low-pass paper settle brush
  playFilteredNoise(bus, {
    startTime: now,
    duration: vary(0.055),
    attack: 0.008,
    peakGain: vary(0.22),
    filterType: 'lowpass',
    freqStart: vary(650),
    freqEnd: vary(420),
    q: 0.7,
  });
}

/**
 * Warm marimba/celesta harmonic chime (E5 + B5 major-fifth bloom with subtle shimmer).
 * Rapid consecutive foundation plays within 2.5s subtly ascend a pentatonic ladder.
 */
export function playFoundation(): void {
  const bus = getBus();
  if (!bus) return;
  const now = bus.ac.currentTime;

  const nowMs = Date.now();
  if (nowMs - lastFoundationMs <= FOUNDATION_COMBO_WINDOW_MS) {
    foundationCombo = Math.min(foundationCombo + 1, FOUNDATION_COMBO_SEMITONES.length - 1);
  } else {
    foundationCombo = 0;
  }
  lastFoundationMs = nowMs;

  const semitoneShift = FOUNDATION_COMBO_SEMITONES[foundationCombo];
  const pitchMul = Math.pow(2, semitoneShift / 12);

  // Subtle soft mallet touch before chime bloom
  playPitchDrop(bus, {
    startTime: now,
    duration: 0.018,
    attack: 0.0015,
    peakGain: 0.055,
    freqStart: vary(420, 0.03),
    freqEnd: vary(210, 0.03),
  });

  // Fundamental E5 bloom
  playAcousticNote(bus, {
    startTime: now,
    freq: 659.25 * pitchMul,
    duration: 0.27,
    volume: 0.16,
    attack: 0.004,
    warmth: 0.25,
    shimmer: 0.08,
  });

  // Warm major-fifth B5 bloom
  playAcousticNote(bus, {
    startTime: now + 0.042,
    freq: 987.77 * pitchMul,
    duration: 0.26,
    volume: 0.125,
    attack: 0.004,
    warmth: 0.2,
    shimmer: 0.09,
  });

  // Delicate octave E6 air shimmer
  playAcousticNote(bus, {
    startTime: now + 0.072,
    freq: 1318.51 * pitchMul,
    duration: 0.21,
    volume: 0.042,
    attack: 0.006,
    warmth: 0.1,
    shimmer: 0,
  });
}

/**
 * Startling dramatic TONJ! interruption:
 * heavy tabletop slam + brass shock stinger + spoken "TONJ!" voice callout.
 */
function speakTonjCallout(): void {
  if (muted || typeof window === 'undefined' || !('speechSynthesis' in window)) return;
  try {
    const synth = window.speechSynthesis;
    synth.cancel();
    const utterance = new SpeechSynthesisUtterance('TONJ!');
    utterance.rate = 1.18;
    utterance.pitch = 0.85;
    utterance.volume = 1.0;
    const voices = synth.getVoices();
    const preferred =
      voices.find((v) => /^ar\b/i.test(v.lang)) ??
      voices.find((v) => /^en\b/i.test(v.lang));
    if (preferred) {
      utterance.voice = preferred;
      if (/^ar\b/i.test(preferred.lang)) {
        utterance.text = 'طنج!';
      }
    }
    synth.speak(utterance);
  } catch {
    // Ignore speech synthesis errors on restricted platforms
  }
}

export function playTonj(): void {
  speakTonjCallout();

  const bus = getBus();
  if (!bus) return;
  const { ac, out } = bus;
  const now = ac.currentTime;

  // 1. Startling crisp tabletop slam transient + heavy sub-bass punch
  playFilteredNoise(bus, {
    startTime: now,
    duration: 0.045,
    attack: 0.001,
    peakGain: 0.72,
    filterType: 'bandpass',
    freqStart: vary(2200, 0.03),
    freqEnd: vary(720, 0.03),
    q: 1.4,
    softCapHz: 6200,
  });

  playPitchDrop(bus, {
    startTime: now,
    duration: 0.14,
    attack: 0.0015,
    peakGain: 0.65,
    freqStart: vary(195, 0.03),
    freqEnd: vary(48, 0.03),
  });

  // 2. Sharp dramatic brass/horn stinger (D3 - A3 - F4 - G#4 tritone bite)
  const hitStart = now + 0.012;
  const hitDur = 0.56;
  const brassFilter = ac.createBiquadFilter();
  brassFilter.type = 'lowpass';
  brassFilter.frequency.setValueAtTime(3400, hitStart);
  brassFilter.frequency.exponentialRampToValueAtTime(640, hitStart + hitDur);
  brassFilter.Q.value = 1.6;
  brassFilter.connect(out);

  const voices: ReadonlyArray<{ freq: number; gain: number; type: OscillatorType }> = [
    { freq: 146.83, gain: 0.24, type: 'sawtooth' }, // D3 brass punch
    { freq: 220.0, gain: 0.2, type: 'triangle' },   // A3 fifth power
    { freq: 349.23, gain: 0.16, type: 'sawtooth' }, // F4 minor edge
    { freq: 415.3, gain: 0.11, type: 'triangle' },  // G#4 startling tension
  ];

  for (const voice of voices) {
    const osc = ac.createOscillator();
    osc.type = voice.type;
    osc.frequency.setValueAtTime(voice.freq * 1.03, hitStart);
    osc.frequency.exponentialRampToValueAtTime(voice.freq, hitStart + 0.045);

    const env = ac.createGain();
    envelope(env.gain, hitStart, 0.012, voice.gain, hitStart + hitDur);

    osc.connect(env);
    env.connect(brassFilter);

    osc.start(hitStart);
    osc.stop(hitStart + hitDur + 0.02);
  }
}

/** Refined mechanical woodblock / watch tick for low-timer urgency without harshness. */
export function playTimerTick(): void {
  const bus = getBus();
  if (!bus) return;
  const now = bus.ac.currentTime;

  tickAlternator = !tickAlternator;
  const cadenceMul = tickAlternator ? 1.0 : 0.94;

  // 22ms woody sine pitch-drop (950Hz -> 520Hz) at refined low volume
  playPitchDrop(bus, {
    startTime: now,
    duration: 0.022,
    attack: 0.0015,
    peakGain: 0.11,
    freqStart: vary(950 * cadenceMul, 0.02),
    freqEnd: vary(520 * cadenceMul, 0.02),
  });

  // Subtle physical woodblock contact click
  playFilteredNoise(bus, {
    startTime: now,
    duration: 0.009,
    attack: 0.001,
    peakGain: 0.045,
    filterType: 'bandpass',
    freqStart: vary(2800 * cadenceMul, 0.02),
    q: 2.2,
    softCapHz: 5500,
  });
}

interface ScoreNote {
  freq: number;
  delay: number;
  dur: number;
  vol: number;
}

type NoteVoice = Pick<AcousticNoteOptions, 'attack' | 'warmth' | 'shimmer'>;

/** Play each note of a score with the same voice, offset from `start`. */
function playScore(
  bus: AudioBus,
  start: number,
  notes: readonly ScoreNote[],
  voice: NoteVoice,
): void {
  for (const n of notes) {
    playAcousticNote(bus, {
      startTime: start + n.delay,
      freq: n.freq,
      duration: n.dur,
      volume: n.vol,
      ...voice,
    });
  }
}

// Warm gentle resolving acoustic cadence: A4 -> G4 -> E4 -> D4
const DEFEAT_CADENCE: readonly ScoreNote[] = [
  { freq: 440.0, delay: 0.0, dur: 0.34, vol: 0.14 }, // A4
  { freq: 392.0, delay: 0.155, dur: 0.34, vol: 0.13 }, // G4
  { freq: 329.63, delay: 0.31, dur: 0.38, vol: 0.125 }, // E4
  { freq: 293.66, delay: 0.475, dur: 0.68, vol: 0.14 }, // D4
];

// Celebratory major-9th harp/celesta arpeggio: C5 -> E5 -> G5 -> B5 -> D6 -> C6
const VICTORY_ARPEGGIO: readonly ScoreNote[] = [
  { freq: 523.25, delay: 0.0, dur: 0.42, vol: 0.135 }, // C5
  { freq: 659.25, delay: 0.075, dur: 0.4, vol: 0.13 }, // E5
  { freq: 783.99, delay: 0.15, dur: 0.4, vol: 0.13 }, // G5
  { freq: 987.77, delay: 0.228, dur: 0.44, vol: 0.125 }, // B5
  { freq: 1174.66, delay: 0.31, dur: 0.48, vol: 0.12 }, // D6
  { freq: 1046.5, delay: 0.405, dur: 0.74, vol: 0.145 }, // C6
];

/**
 * Game over musical resolution: a lush major-9th arpeggio over a C4/G4 bass
 * when the viewer won, a warm resolving cadence over an A3 cushion when they lost.
 */
export function playGameOver(won: boolean): void {
  const bus = getBus();
  if (!bus) return;
  const now = bus.ac.currentTime;

  if (!won) {
    playScore(bus, now, DEFEAT_CADENCE, { attack: 0.008, warmth: 0.2, shimmer: 0.035 });
    // Soft A3 bass cushion under final D4 resolution
    playAcousticNote(bus, {
      startTime: now + 0.475,
      freq: 220.0,
      duration: 0.64,
      volume: 0.07,
      attack: 0.015,
      warmth: 0.14,
      shimmer: 0,
    });
    return;
  }

  // Warm harp bass anchor (C4 + G4) blooming gently underneath the arpeggio
  playAcousticNote(bus, {
    startTime: now,
    freq: 261.63,
    duration: 0.78,
    volume: 0.085,
    attack: 0.012,
    warmth: 0.18,
    shimmer: 0.02,
  });
  playAcousticNote(bus, {
    startTime: now + 0.035,
    freq: 392.0,
    duration: 0.72,
    volume: 0.06,
    attack: 0.012,
    warmth: 0.15,
    shimmer: 0.02,
  });
  playScore(bus, now, VICTORY_ARPEGGIO, { attack: 0.005, warmth: 0.24, shimmer: 0.085 });
}

/** Ultra-subtle 12ms tactile tap for UI controls and buttons. */
export function playUiClick(): void {
  const bus = getBus();
  if (!bus) return;
  const now = bus.ac.currentTime;

  playPitchDrop(bus, {
    startTime: now,
    duration: 0.012,
    attack: 0.001,
    peakGain: vary(0.07, 0.03),
    freqStart: vary(620, 0.03),
    freqEnd: vary(340, 0.03),
  });

  playFilteredNoise(bus, {
    startTime: now,
    duration: 0.007,
    attack: 0.001,
    peakGain: 0.035,
    filterType: 'bandpass',
    freqStart: vary(3000, 0.03),
    q: 1.8,
    softCapHz: 5600,
  });
}
