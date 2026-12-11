/**
 * Card game sound effects using the Web Audio API.
 * No external files needed — all sounds are synthesised.
 * AudioContext requires a user gesture; we create it on first click/tap/key to avoid console spam.
 */

let ctx: AudioContext | null = null;

function setupUnlock(): void {
  const unlock = () => {
    if (!ctx) {
      ctx = new AudioContext();
    }
    if (ctx.state === 'suspended') {
      ctx.resume().catch(() => {});
    }
  };
  ['click', 'keydown', 'touchstart'].forEach((ev) =>
    document.addEventListener(ev, unlock, { once: true, passive: true, capture: true }),
  );
}
setupUnlock();

const MUTE_STORAGE_KEY = 'tonj_muted';

function readStoredMute(): boolean {
  try {
    return localStorage.getItem(MUTE_STORAGE_KEY) === '1';
  } catch {
    // Storage can be blocked (private mode, sandboxed iframes); default to sound on.
    return false;
  }
}

let muted = readStoredMute();

export function isMuted(): boolean {
  return muted;
}

/** Mute or unmute all sound effects; the choice is remembered across visits. */
export function setMuted(value: boolean): void {
  muted = value;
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

function getCtx(): AudioContext | null {
  if (muted || !ctx) return null;
  if (ctx.state === 'suspended') ctx.resume().catch(() => {});
  return ctx;
}

/* ---- low-level helpers ---- */

function noise(
  ac: AudioContext,
  duration: number,
  volume: number,
  bandHz: [number, number],
): AudioBufferSourceNode {
  const sampleRate = ac.sampleRate;
  const len = sampleRate * duration;
  const buf = ac.createBuffer(1, len, sampleRate);
  const data = buf.getChannelData(0);
  for (let i = 0; i < len; i++) data[i] = (Math.random() * 2 - 1) * volume;

  const src = ac.createBufferSource();
  src.buffer = buf;

  const bp = ac.createBiquadFilter();
  bp.type = 'bandpass';
  bp.frequency.value = (bandHz[0] + bandHz[1]) / 2;
  bp.Q.value = 1;

  src.connect(bp).connect(ac.destination);
  return src;
}

function tone(
  ac: AudioContext,
  freq: number,
  duration: number,
  volume: number,
  type: OscillatorType = 'sine',
): OscillatorNode {
  const osc = ac.createOscillator();
  osc.type = type;
  osc.frequency.value = freq;

  const gain = ac.createGain();
  gain.gain.setValueAtTime(volume, ac.currentTime);
  gain.gain.exponentialRampToValueAtTime(0.001, ac.currentTime + duration);

  osc.connect(gain).connect(ac.destination);
  return osc;
}

/* ---- public sound effects ---- */

/** Short snap — card placed on a pile */
export function playCardPlace(): void {
  const ac = getCtx();
  if (!ac) return;
  const n = noise(ac, 0.06, 0.4, [800, 4000]);
  n.start(ac.currentTime);
  n.stop(ac.currentTime + 0.06);
}

/** Lighter flick — card picked up / flipped */
export function playCardFlip(): void {
  const ac = getCtx();
  if (!ac) return;
  const n = noise(ac, 0.04, 0.25, [2000, 6000]);
  n.start(ac.currentTime);
  n.stop(ac.currentTime + 0.04);
}

/** Slide sound — card dealt / drawn from hand */
export function playCardDraw(): void {
  const ac = getCtx();
  if (!ac) return;
  const n = noise(ac, 0.1, 0.3, [600, 3000]);
  n.start(ac.currentTime);
  n.stop(ac.currentTime + 0.1);
}

/** Discard — softer thud */
export function playCardDiscard(): void {
  const ac = getCtx();
  if (!ac) return;
  const n = noise(ac, 0.08, 0.3, [400, 2000]);
  n.start(ac.currentTime);
  n.stop(ac.currentTime + 0.08);
}

/** Foundation stack — satisfying ding */
export function playFoundation(): void {
  const ac = getCtx();
  if (!ac) return;
  const t = tone(ac, 880, 0.2, 0.15, 'sine');
  t.start(ac.currentTime);
  t.stop(ac.currentTime + 0.2);

  const t2 = tone(ac, 1320, 0.15, 0.1, 'sine');
  t2.start(ac.currentTime + 0.05);
  t2.stop(ac.currentTime + 0.2);
}

/** Tonj alert — dramatic descending tone */
export function playTonj(): void {
  const ac = getCtx();
  if (!ac) return;
  const osc = ac.createOscillator();
  osc.type = 'sawtooth';
  osc.frequency.setValueAtTime(600, ac.currentTime);
  osc.frequency.exponentialRampToValueAtTime(200, ac.currentTime + 0.4);

  const gain = ac.createGain();
  gain.gain.setValueAtTime(0.18, ac.currentTime);
  gain.gain.exponentialRampToValueAtTime(0.001, ac.currentTime + 0.5);

  osc.connect(gain).connect(ac.destination);
  osc.start(ac.currentTime);
  osc.stop(ac.currentTime + 0.5);
}

/** Timer warning — short beep when running low */
export function playTimerTick(): void {
  const ac = getCtx();
  if (!ac) return;
  const t = tone(ac, 1000, 0.08, 0.08, 'square');
  t.start(ac.currentTime);
  t.stop(ac.currentTime + 0.08);
}

/** Game over — two-note chime */
export function playGameOver(): void {
  const ac = getCtx();
  if (!ac) return;
  const t1 = tone(ac, 523, 0.3, 0.15, 'sine');
  t1.start(ac.currentTime);
  t1.stop(ac.currentTime + 0.3);

  const t2 = tone(ac, 392, 0.4, 0.12, 'sine');
  t2.start(ac.currentTime + 0.3);
  t2.stop(ac.currentTime + 0.7);
}
