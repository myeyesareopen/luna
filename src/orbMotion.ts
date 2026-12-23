export const activeScale = 1.25;

// Smooth both endpoints without overshoot, even when speech is interrupted.
export function ease(t: number) {
  const x = Math.min(1, Math.max(0, t));
  return x * x * (3 - 2 * x);
}

export class VoiceEnvelope {
  private level = 0;
  private smooth = 0;
  sample(volume: number, elapsedMs: number) {
    const dt = Math.min(70, Math.max(0, elapsedMs));
    const input = Math.min(1, Math.max(0, (volume - 0.08) / 0.92));
    // Follow syllables quickly, then let the glow decay through short gaps.
    this.level += (input - this.level) * (1 - Math.exp(-dt / (input > this.level ? 52 : 146)));
    this.smooth += (this.level - this.smooth) * (1 - Math.exp(-dt / 72));
    return this.smooth < 0.001 ? 0 : this.smooth;
  }
}
