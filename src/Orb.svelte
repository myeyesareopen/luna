<script lang="ts">
  import { onMount } from 'svelte';
  interface Props {
    mood?: string;
    running?: boolean;
    travel?: number;
    still?: boolean;
    energy?: number;
  }

  let { mood = 'idle', running = true, travel = 0, still = false, energy = 0 }: Props = $props();
  let canvas: HTMLCanvasElement = $state()!;
  let fallback = $state(false);
  onMount(() => {
    let cleanup: undefined | (() => void);
    let alive = true;
    import('./particles')
      .then(({ renderOrb }) => {
        if (!alive) return;
        try {
          cleanup = renderOrb(canvas, () => ({ mood, running, still, energy, travel }));
        } catch (e) {
          fallback = true;
          console.error(e);
        }
      })
      .catch(() => (fallback = true));
    return () => {
      alive = false;
      cleanup?.();
    };
  });
</script>

<div class={['orbfx', { fallback }]} style:--travel={travel} aria-hidden="true">
  <div class="core"></div>
  <canvas bind:this={canvas}></canvas>
</div>

<style>
  .orbfx {
    position: relative;
    width: 100%;
    height: 100%;
    isolation: isolate;
    container-type: size;
    pointer-events: none;
  }
  .core {
    position: absolute;
    inset: 17.2%;
    border-radius: 50%;
    background:
      radial-gradient(ellipse at 32% 20%, #31ecfd5e, transparent 47%),
      radial-gradient(ellipse at 66% 80%, #885dfd6e, transparent 50%),
      radial-gradient(circle, #11284d 0%, #07142f 51%, #0b2f52 78%, #54e7ee 94%);
    box-shadow:
      inset 0 0 0 calc(1.16cqw - var(--travel) * 0.25cqw) #8ceaff7a,
      inset 1cqw 1.8cqw 6.5cqw #64faff80,
      inset -1.7cqw -2.4cqw 6.5cqw #794bffbd,
      0 0 calc(11.63cqw - var(--travel) * 2.3cqw) #38d8fe82,
      0 0 calc(20.93cqw - var(--travel) * 4.2cqw) #3a78fd44;
  }
  canvas {
    position: absolute;
    width: 100%;
    height: 100%;
    inset: 0;
  }
  .fallback .core:after,
  .fallback .core:before {
    content: '';
    position: absolute;
    inset: 4% -8%;
    border-radius: 100%;
    border: 2px dotted #72eaff;
    animation: rotate 4s linear infinite;
  }
  .fallback .core:before {
    animation-direction: reverse;
    inset: -9% 9%;
    border: 1px solid #c8a9ff;
  }
  @keyframes rotate {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .fallback .core:after,
    .fallback .core:before {
      animation: none;
    }
  }
</style>
