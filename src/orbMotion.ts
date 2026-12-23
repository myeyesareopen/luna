// Relative to the shorter side of the monitor. The core fills 65.6% of the canvas.
export const stageSide = 0.3 / 0.656;

export function pose(origin: { x: number; y: number; side: number }, travel: number) {
  const rest = 1 - travel;
  const scale = travel + (origin.side / stageSide) * rest;
  const x = (origin.x - 0.5) * 100 * rest;
  const y = (origin.y - 0.5) * 100 * rest;
  return 'translate3d(' + x + 'vw,' + y + 'vh,0) scale(' + scale + ')';
}

// Smooth both endpoints without overshoot, including when a flight is interrupted.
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
