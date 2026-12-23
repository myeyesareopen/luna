<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { invoke } from '@tauri-apps/api/core';
  import { controlSpeech, type Speech } from './speech';
  import { ease, pose, stageSide, VoiceEnvelope } from './orbMotion';
  import Orb from './Orb.svelte';

  interface Props {
    status: Speech | undefined;
    mood: string;
    still: boolean;
    visible: boolean;
  }

  let { status, mood, still, visible }: Props = $props();
  let flight: HTMLDivElement;
  let surface: HTMLDivElement;
  let phase = $derived(status?.phase);
  let flightId = $derived(status?.origin?.id);
  let live = $derived(!!flightId);
  let travel = $state(0);
  let amplitude = $state(0);
  let volume = 0;
  let reduced = $state(false);
  const expanded = matchMedia('(min-width: 180px) and (min-height: 180px)');

  onMount(() => {
    const meter = listen<number>(
      'speech-level',
      ({ payload }) => {
        volume = payload;
      },
      { target: 'main' },
    );
    return () => void meter.then((off) => off());
  });

  // One animation per flight, not per status update. The original Orb stays mounted.
  $effect(() => {
    const id = flightId;
    if (id) return untrack(() => fly(id));
  });

  function fly(id: number) {
    const origin = status!.origin!;
    reduced = still || matchMedia('(prefers-reduced-motion: reduce)').matches;
    const envelope = new VoiceEnvelope();
    const canvas = surface.querySelector('canvas');
    const before = flight.getBoundingClientRect();
    const stats = {
      input: 0,
      output: 0,
      thinkingFrames: 0,
      focused: false,
      diameter: 0,
      centerError: 0,
      reducedMotion: reduced,
      landingError: 0,
      sizeError: 0,
      speakingDrift: 0,
      peakScale: 1,
      sameCanvas: false,
      returnFrames: 0,
    };
    let frame = 0,
      start = 0,
      last = 0,
      retreat = 0,
      turnAt = 0;
    let stopped = false;
    volume = 0;
    travel = 0;
    flight.style.setProperty('--pose', pose(origin, 0));
    // Install the exact docked pose before Windows expands this same webview.
    void invoke('speech_stage', { id, landed: false })
      .then(() => {
        if (!stopped) frame = requestAnimationFrame(animate);
      })
      .catch(() => {
        if (!stopped) void controlSpeech('stop');
      });

    function animate(t: number) {
      const leaving = phase === 'returning';
      if (!expanded.matches && !leaving) {
        frame = requestAnimationFrame(animate);
        return;
      }
      if (!start) start = last = t;
      const dt = t - last;
      last = t;
      if (leaving && !retreat) {
        retreat = t;
        turnAt = travel;
      }
      const position = leaving
        ? turnAt * (1 - ease((t - retreat) / (reduced ? 150 : 820)))
        : ease((t - start) / (reduced ? 150 : 960));
      if (position !== travel) {
        travel = position;
        flight.style.setProperty('--pose', pose(origin, reduced && position > 0 ? 1 : position));
        if (reduced) flight.style.opacity = String(position);
      }
      const talking = phase === 'listening' || phase === 'speaking';
      amplitude = envelope.sample(talking && !reduced ? volume : 0, dt) * travel;
      // The center never moves in response to sound. Only a gentle radial pulse remains.
      const scale = 1 + amplitude * 0.024;
      surface.style.transform = 'scale(' + scale + ')';
      if (status?.preview) {
        stats.focused ||= document.hasFocus();
        if (phase === 'listening') stats.input = Math.max(stats.input, amplitude);
        if (phase === 'thinking') stats.thinkingFrames++;
        if (phase === 'speaking') {
          stats.output = Math.max(stats.output, amplitude);
          stats.peakScale = Math.max(stats.peakScale, scale);
          if (position === 1) {
            const box = surface.getBoundingClientRect();
            stats.speakingDrift = Math.max(stats.speakingDrift, centerOffset(box));
          }
        }
        if (phase === 'follow' && !stats.diameter) {
          const box = flight.getBoundingClientRect();
          stats.diameter = (box.width * 0.656) / Math.min(innerWidth, innerHeight);
          stats.centerError = centerOffset(box);
        }
        if (leaving) stats.returnFrames++;
      }
      frame = requestAnimationFrame(leaving && position === 0 ? landed : animate);
    }

    function centerOffset(box: DOMRect) {
      return Math.hypot(
        box.x + (box.width - innerWidth) / 2,
        box.y + (box.height - innerHeight) / 2,
      );
    }

    function landed() {
      if (status?.preview) {
        const box = flight.getBoundingClientRect();
        stats.landingError =
          Math.hypot(
            box.x + box.width / 2 - origin.x * innerWidth,
            box.y + box.height / 2 - origin.y * innerHeight,
          ) * devicePixelRatio;
        stats.sizeError = Math.abs(box.width - before.width) * devicePixelRatio;
        stats.sameCanvas = !!canvas && canvas === surface.querySelector('canvas');
      }
      void invoke('speech_stage', { id, landed: true, result: status?.preview ? stats : null });
    }

    return () => {
      stopped = true;
      cancelAnimationFrame(frame);
      amplitude = travel = 0;
      surface.style.removeProperty('transform');
      flight.style.removeProperty('opacity');
      flight.style.removeProperty('--pose');
    };
  }
</script>

<div
  class={[
    'stage',
    {
      moving: live,
      still: still || reduced,
      thinking: phase === 'thinking',
      returning: phase === 'returning',
    },
  ]}
>
  <div class="flight" bind:this={flight} style:--side={stageSide * 100 + 'vmin'}>
    <div class="surface" bind:this={surface}>
      {#if live}<div class="bloom" style:opacity={(0.22 + amplitude * 0.58) * travel}></div>{/if}
      <Orb
        {travel}
        mood={live ? phase : mood}
        running={live || visible}
        {still}
        energy={amplitude}
      />
      {#if live}
        <div class="orbit first"></div>
        <div class="orbit second"></div>
      {/if}
    </div>
    {#if live}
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
    {/if}
  </div>
</div>

<style>
  .stage {
    position: relative;
    width: 100%;
    height: 100%;
    pointer-events: none;
    display: grid;
    grid-template: 100% / 100%;
    place-items: center;
  }
  .flight,
  .surface {
    position: relative;
    width: 100%;
    height: 100%;
  }
  .moving .flight,
  .moving .surface {
    will-change: transform;
  }
  /* Shrinking the native window restores the 86px layout in that same frame. */
  @media (min-width: 180px) and (min-height: 180px) {
    .moving .flight {
      width: var(--side);
      height: var(--side);
      transform: var(--pose);
    }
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
  .moving:not(.returning) .caption {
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
