<script lang="ts">
  import { onMount } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { invoke } from '@tauri-apps/api/core';
  import { watchSpeech, type Speech } from './speech';
  import Orb from './Orb.svelte';

  // The actual sphere inside Orb is 65.6% of the canvas. Its outer orbits
  // and soft glow extend beyond the requested 30% diameter.
  const side = 0.3 / 0.656;
  let flight: HTMLDivElement;
  let surface: HTMLDivElement;
  let status = $state<Speech>();
  let phase = $derived(status?.phase);
  let live = $derived(!!status?.origin);
  let still = $state(false);
  let volume = 0;
  let amplitude = $state(0);
  let current: Animation | undefined;
  const previewStats = () => ({
    input: 0,
    output: 0,
    thinkingFrames: 0,
    focused: false,
    diameter: 0,
    centerError: 0,
    reducedMotion: false,
  });
  let preview = previewStats();

  function display(next: Speech) {
    const wasOpen = live;
    status = next;
    if (!next.origin || (wasOpen && next.phase !== 'returning')) return;
    still =
      localStorage.getItem('still') === 'true' ||
      matchMedia('(prefers-reduced-motion: reduce)').matches;
    const { x, y, side: start } = next.origin;
    const atHome =
      'translate3d(' +
      (x - 0.5) * 100 +
      'vw,' +
      (y - 0.5) * 100 +
      'vh,0) scale(' +
      start / side +
      ')';
    const center = 'translate3d(0,0,0) scale(1)';
    const leaving = next.phase === 'returning';
    if (next.preview && !leaving) preview = previewStats();
    const from = leaving ? getComputedStyle(flight).transform : atHome;
    current?.cancel();
    current = flight.animate(
      still
        ? [{ opacity: Number(leaving) }, { opacity: Number(!leaving) }]
        : [{ transform: from }, { transform: leaving ? atHome : center }],
      {
        duration: still ? 130 : leaving ? 635 : 825,
        easing: 'cubic-bezier(.33,0,.12,1)',
        fill: 'forwards',
      },
    );
  }

  onMount(() => {
    const stop = watchSpeech(display);
    const meter = listen<number>(
      'speech-level',
      ({ payload }) => {
        volume = payload;
      },
      { target: 'speech' },
    );
    let id = 0,
      last = 0;
    function animate(t: number) {
      const dt = Math.min(t - last, 70);
      last = t;
      const goal = (phase === 'listening' || phase === 'speaking') && !still ? volume : 0;
      amplitude += (goal - amplitude) * (1 - Math.exp(-dt / (goal > amplitude ? 39 : 113)));
      if (amplitude < 0.001) amplitude = 0;
      const a = amplitude;
      if (status?.preview && live) {
        preview.reducedMotion = still;
        preview.focused ||= document.hasFocus();
        if (phase === 'listening') preview.input = Math.max(preview.input, a);
        if (phase === 'speaking') preview.output = Math.max(preview.output, a);
        if (phase === 'thinking') preview.thinkingFrames++;
        if (phase === 'follow' && !preview.diameter) {
          const box = flight.getBoundingClientRect();
          preview.diameter = (box.width * 0.656) / Math.min(innerWidth, innerHeight);
          preview.centerError = Math.hypot(
            box.x + (box.width - innerWidth) / 2,
            box.y + (box.height - innerHeight) / 2,
          );
          void invoke('speech_preview_result', { result: preview });
        }
      }
      const dx = a * (Math.sin(t * 0.047) * 0.22 + Math.sin(t * 0.079) * 0.12);
      const dy = a * (Math.cos(t * 0.052) * 0.24 + Math.sin(t * 0.091) * 0.11);
      surface.style.transform =
        'translate3d(' +
        dx +
        'vmin,' +
        dy +
        'vmin,0) scale(' +
        (1 + a * (0.076 + 0.013 * Math.sin(t * 0.068))) +
        ')';
      id = requestAnimationFrame(animate);
    }
    id = requestAnimationFrame(animate);
    return () => {
      cancelAnimationFrame(id);
      stop();
      void meter.then((off) => off());
    };
  });
</script>

<div
  class={[
    'stage',
    { live, still, thinking: phase === 'thinking', returning: phase === 'returning' },
  ]}
>
  <div class="flight" bind:this={flight} style:--side={side * 100 + 'vmin'}>
    <div class="surface" bind:this={surface}>
      <div class="bloom" style:opacity={0.3 + amplitude * 0.65}></div>
      <Orb large mood={phase || 'idle'} running={live} {still} energy={amplitude} />
      <div class="orbit first"></div>
      <div class="orbit second"></div>
    </div>
    <div class="caption">
      <div class="label" role="status">
        {#if phase === 'thinking'}
          <span class="dots"
            >{#each [0, 1, 2] as i}<i style:animation-delay={i * 0.16 + 's'}></i>{/each}</span
          >
        {:else if phase === 'follow'}
          <span class="timer"></span>
        {:else if phase !== 'error'}
          <span class="sound"
            >{#each [7, 15, 21, 12, 6] as h}<i style:height={4 + amplitude * h + 'px'}
              ></i>{/each}</span
          >
        {/if}
        {status?.preview ? '预览 · ' : ''}{status?.message || ''}
      </div>
    </div>
  </div>
</div>

<style>
  .stage {
    position: fixed;
    inset: 0;
    pointer-events: none;
    display: grid;
    place-items: center;
    visibility: hidden;
  }
  .live {
    visibility: visible;
  }
  .flight,
  .surface {
    position: relative;
    width: var(--side);
    height: var(--side);
    will-change: transform;
  }
  .bloom {
    position: absolute;
    inset: -8%;
    border-radius: 50%;
    background: radial-gradient(
      circle,
      #67eeff66 0 34%,
      #488eff52 43%,
      #9061ff25 53%,
      transparent 69%
    );
  }
  .orbit {
    position: absolute;
    inset: 10%;
    border-radius: 50%;
    opacity: 0;
    transition: opacity 0.42s;
  }
  .orbit::after {
    content: '';
    position: absolute;
    width: 1.5%;
    aspect-ratio: 1;
    top: 49.25%;
    right: -0.75%;
    border-radius: 50%;
    background: #edffff;
    box-shadow:
      0 0 7px 2px #72f8ff,
      0 0 18px 4px #23b6ff;
  }
  .thinking .orbit {
    opacity: 1;
  }
  .first {
    background: conic-gradient(from 90deg, transparent 70%, #80ffff);
    mask-image: radial-gradient(closest-side, transparent 98.6%, black 99.3%);
  }
  .second {
    inset: 7%;
    background: conic-gradient(from 90deg, #cbb6ff, transparent 30%);
    mask-image: radial-gradient(closest-side, transparent 99%, black 99.5%);
  }
  .thinking .first {
    animation: spin 1.65s linear infinite;
  }
  .thinking .second {
    animation: spin 2.8s linear infinite reverse;
  }
  .caption {
    position: absolute;
    top: 99%;
    width: 100%;
    display: flex;
    justify-content: center;
    transition: opacity 0.22s;
  }
  .live:not(.returning) .caption {
    animation: appear 0.38s 0.53s backwards;
  }
  .returning .caption {
    opacity: 0;
  }
  .label {
    display: flex;
    align-items: center;
    gap: 10px;
    white-space: nowrap;
    padding: 8px 17px;
    font-size: 14px;
    letter-spacing: 0.6px;
    color: #f0f8ff;
    background: #0a1730eb;
    border: 1px solid #a8d7ff42;
    border-radius: 28px;
    box-shadow: 0 7px 24px #040e2533;
  }
  .sound,
  .dots {
    display: flex;
    height: 21px;
    align-items: center;
    gap: 3px;
    color: #7ff6ee;
  }
  i {
    width: 3px;
    border-radius: 9px;
    background: currentColor;
  }
  .dots i {
    width: 4px;
    height: 4px;
    color: #ceb6ff;
    animation: hop 1s ease-in-out infinite;
  }
  .timer {
    width: 10px;
    height: 10px;
    background: #83f8ee;
    border-radius: 50%;
    box-shadow: 0 0 8px #46e9f8a6;
    animation: breathe 1.8s ease-in-out infinite alternate;
  }
  .still * {
    animation: none !important;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes appear {
    from {
      opacity: 0;
      transform: translateY(-5px);
    }
  }
  @keyframes hop {
    50% {
      transform: translateY(-3px);
      opacity: 0.5;
    }
  }
  @keyframes breathe {
    to {
      opacity: 0.45;
    }
  }
</style>
