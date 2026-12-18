let audioCtx: AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  if (typeof window === "undefined") return null;
  const Ctor =
    window.AudioContext ||
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!Ctor) return null;
  if (!audioCtx) {
    audioCtx = new Ctor();
  }
  if (audioCtx.state === "suspended") {
    void audioCtx.resume().catch(() => {});
  }
  return audioCtx;
}

function playTone(freqs: number[], durationSec: number, gainPeak: number) {
  const ctx = getAudioContext();
  if (!ctx) return;

  const now = ctx.currentTime;
  freqs.forEach((freq, idx) => {
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    const start = now + idx * 0.085;
    osc.type = "sine";
    osc.frequency.setValueAtTime(freq, start);

    gain.gain.setValueAtTime(0.0001, start);
    gain.gain.exponentialRampToValueAtTime(gainPeak, start + 0.02);
    gain.gain.exponentialRampToValueAtTime(0.0001, start + durationSec);

    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start(start);
    osc.stop(start + durationSec + 0.02);
  });
}

export function playCompletionSound(enabled: boolean): void {
  if (!enabled) return;
  try {
    playTone([587.33, 880], 0.22, 0.06);
  } catch {
    // Ignore blocked audio autoplay contexts cleanly.
  }
}

export function playFailureSound(enabled: boolean): void {
  if (!enabled) return;
  try {
    playTone([311.13, 246.94], 0.25, 0.06);
  } catch {
    // Ignore blocked audio autoplay contexts cleanly.
  }
}
