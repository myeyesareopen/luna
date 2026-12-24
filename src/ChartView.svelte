<script lang="ts">
  import { ChartNoAxesColumn, ChartPie, ChartSpline, Table2 } from 'lucide-svelte';
  import { axisLabel, axisNames, curve, displayValue, scale, slices } from './chartGeometry';
  import type { Chart } from './richText';

  let { chart }: { chart: Chart } = $props();
  const id = $props.id();
  let asTable = $state(false);
  let selected = $state<number | undefined>();
  let width = $state(340);
  const bars = $derived(chart.type === 'bar');
  const pie = $derived(chart.type === 'pie');
  const values = $derived(chart.values);
  const count = $derived(values.length);
  const active = $derived(
    selected ?? (chart.type === 'line' ? count - 1 : values.indexOf(Math.max(...values))),
  );
  const sum = $derived(values.reduce((a, b) => a + b, 0));
  const sectors = $derived(pie ? slices(values) : []);
  const colors = [
    '#62e3cf',
    '#95adff',
    '#ffbf7a',
    '#ed92bf',
    '#a7dc80',
    '#c6a5ff',
    '#65c6ff',
    '#ff8a7b',
    '#f4e188',
    '#83b6b0',
  ];
  const percent = (i: number) =>
    (sectors[i].fraction * 100).toLocaleString('en-US', { maximumFractionDigits: 2 }) + '%';
  const unit = $derived(chart.unit ? ' ' + chart.unit : '');
  const caption = $derived(chart.labels[active] + ' · ' + displayValue(values[active]) + unit);
  const axis = $derived(scale(values, bars));
  const ticks = $derived(
    axis.ticks.map((v) => ({ value: v, label: axisLabel(v, axis.ticks[0] - axis.ticks[1]) })),
  );
  const w = $derived(Math.max(208, width));
  const left = $derived(
    Math.min(w * 0.34, Math.max(...ticks.map((t) => t.label.length)) * 6.5 + 13),
  );
  const top = 11,
    bottom = 141;
  const right = $derived(w - 10);
  const inner = $derived(right - left);
  const step = $derived(inner / (bars ? count : Math.max(1, count - 1)));
  const barWidth = $derived(Math.min(step * 0.64, 42));
  const y = (v: number) => bottom - ((v - axis.low) / (axis.high - axis.low)) * (bottom - top);
  const points = $derived(
    values.map((v, i) => ({ x: left + (i + (bars ? 0.5 : 0)) * step, y: y(v) })),
  );
  const labels = $derived(axisNames(chart.labels, inner, bars));
  const path = $derived(!bars && !pie ? curve(points) : '');
  const baseline = $derived(y(0));

  function inspect(e: PointerEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const x = ((e.clientX - box.left) * w) / box.width;
    const i = bars ? Math.floor((x - left) / step) : Math.round((x - left) / step);
    selected = Math.max(0, Math.min(count - 1, i));
  }

  function selectSlice(e: PointerEvent) {
    const box = (e.currentTarget as SVGSVGElement).getBoundingClientRect();
    const dx = e.clientX - box.left - box.width / 2,
      dy = e.clientY - box.top - box.height / 2;
    if (Math.hypot(dx, dy) > (box.width * 55) / 120) return;
    let angle = (Math.atan2(dx, -dy) / (Math.PI * 2) + 1) % 1;
    const i = sectors.findIndex(({ fraction }) => (angle -= fraction) < 0);
    if (i >= 0) selected = i;
  }
</script>

<figure class="chart-card" aria-label={chart.title}>
  <figcaption>
    <div class="heading">{chart.title}</div>
    <button
      class="toggle"
      aria-label={asTable ? '返回图表' : '查看图表数据'}
      aria-pressed={asTable}
      onclick={() => (asTable = !asTable)}
    >
      {#if !asTable}<Table2 size={13} />数据
      {:else if pie}<ChartPie size={13} />饼图
      {:else if bars}<ChartNoAxesColumn size={13} />柱状图
      {:else}<ChartSpline size={13} />折线图{/if}
    </button>
  </figcaption>
  {#if asTable}
    <div class="numbers">
      <table>
        <thead
          ><tr
            ><th>项目</th><th>数值{chart.unit ? '（' + chart.unit + '）' : ''}</th>{#if pie}<th
                >占比</th
              >{/if}</tr
          ></thead
        >
        <tbody>
          {#each values as value, i}
            <tr
              ><td>{chart.labels[i]}</td><td>{displayValue(value)}</td>{#if pie}<td>{percent(i)}</td
                >{/if}</tr
            >
          {/each}
        </tbody>
      </table>
    </div>
  {:else}
    <div class="metric">
      <strong>{displayValue(values[active])}</strong>
      {#if chart.unit}<span class="unit">{chart.unit}</span>{/if}
      <span class="name" title={chart.labels[active]}>{chart.labels[active]}</span>
    </div>
    {#if pie}
      <div class="composition">
        <svg
          class="pie"
          viewBox="0 0 120 120"
          role="img"
          aria-label={caption}
          onpointermove={selectSlice}
          onpointerdown={selectSlice}
        >
          {#each sectors as sector, i}
            <path
              d={sector.path}
              fill={colors[i]}
              stroke="#121e30"
              stroke-width="1.5"
              opacity={active === i ? 1 : 0.82}
              transform={active === i ? 'translate(-2.4 -2.4) scale(1.04)' : undefined}
            />
          {/each}
        </svg>
        <div class="legend">
          {#each values as value, i}
            <button
              class={{ chosen: active === i }}
              aria-pressed={active === i}
              title={chart.labels[i] + ' · ' + displayValue(value) + unit}
              onpointerenter={() => (selected = i)}
              onclick={() => (selected = i)}
              onfocus={() => (selected = i)}
            >
              <i style:background={colors[i]}></i><span>{chart.labels[i]}</span><b>{percent(i)}</b>
            </button>
          {/each}
        </div>
      </div>
      <div class="total">合计 <b>{displayValue(sum)}{unit}</b></div>
    {:else}
      <div
        class="plot"
        role="group"
        aria-label="逐项查看"
        bind:clientWidth={width}
        onpointermove={inspect}
        onpointerdown={inspect}
      >
        <svg viewBox={'0 0 ' + w + ' 170'} role="img" aria-label={chart.title + '，' + caption}>
          <defs>
            <linearGradient id={id + '-fill'} x1="0" x2="0" y1="0" y2="1">
              <stop offset="0%" stop-color="#57ead5" stop-opacity=".34" />
              <stop offset="100%" stop-color="#57ead5" stop-opacity=".015" />
            </linearGradient>
          </defs>
          {#each ticks as tick}
            <line
              x1={left}
              x2={right}
              y1={y(tick.value)}
              y2={y(tick.value)}
              stroke={bars && tick.value === 0 ? '#889db8' : '#354357'}
              stroke-dasharray={tick.value === 0 ? '' : '3 3'}
            />
            <text
              x={left - 9}
              y={y(tick.value) + 4}
              text-anchor="end"
              textLength={tick.label.length * 6.4 > left - 10 ? left - 10 : undefined}
              lengthAdjust="spacingAndGlyphs">{tick.label}</text
            >
          {/each}
          {#if bars}
            {#each points as p, i}
              <rect
                x={p.x - barWidth / 2}
                y={Math.min(p.y, baseline)}
                width={barWidth}
                height={Math.abs(p.y - baseline)}
                rx={Math.min(4, barWidth / 4)}
                fill={values[i] < 0 ? '#ffa996' : '#68dfcf'}
                opacity={i === active ? 1 : 0.68}
              />
            {/each}
          {:else}
            <path
              d={path + ' L' + right + ',' + bottom + ' L' + left + ',' + bottom + ' Z'}
              fill={'url(#' + id + '-fill)'}
            />
            <path d={path} fill="none" stroke="#69e6d4" stroke-width="2.3" stroke-linecap="round" />
            <line
              x1={points[active].x}
              x2={points[active].x}
              y1={top}
              y2={bottom}
              stroke="#8cdacb8c"
              stroke-dasharray="3 3"
            />
            {#if count <= 16}
              {#each points as p}<circle
                  cx={p.x}
                  cy={p.y}
                  r="2.7"
                  fill="#192d3b"
                  stroke="#77e9db"
                  stroke-width="1.5"
                />{/each}
            {/if}
            <circle cx={points[active].x} cy={points[active].y} r="8" fill="#7cf9e138" />
            <circle
              cx={points[active].x}
              cy={points[active].y}
              r="4.3"
              fill="#6fe8d5"
              stroke="#efffff"
              stroke-width="1.6"
            />
          {/if}
          {#each labels as item}
            <text
              x={Math.max(item.half, Math.min(w - item.half, points[item.index].x))}
              y="161"
              text-anchor="middle"
              class={{ bright: item.index === active }}>{item.short}</text
            >
          {/each}
        </svg>
        <input
          type="range"
          min="0"
          max={count - 1}
          step="1"
          value={active}
          aria-label="查看图表各项数值"
          aria-valuetext={caption}
          oninput={(e) => (selected = e.currentTarget.valueAsNumber)}
          style:left={left + 'px'}
          style:width={inner + 'px'}
        />
      </div>
    {/if}
  {/if}
</figure>

<style>
  .chart-card {
    display: block;
    margin: 10px 0;
    border-radius: 14px;
    padding: 12px 13px 10px;
    border: 1px solid #c7e4ff28;
    background: linear-gradient(145deg, #17263b, #101a2a 88%);
    color: #edf5ff;
    font:
      13px/1.45 'Segoe UI',
      'Microsoft YaHei UI',
      sans-serif;
    font-variant-numeric: tabular-nums;
    white-space: normal;
    overflow-wrap: anywhere;
    container-type: inline-size;
  }
  .chart-card:only-child {
    margin: 0;
  }
  figcaption,
  .metric,
  .total {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  figcaption {
    justify-content: space-between;
  }
  .heading {
    font-size: 14px;
    font-weight: 600;
    line-height: 1.45;
  }
  .toggle {
    font-size: 12px;
    gap: 4px;
    padding: 4px 8px;
    flex-shrink: 0;
    background: #91b5de10;
    color: #cee1ef;
    border: 1px solid #bad7ee24;
    border-radius: 8px;
  }
  .toggle:hover,
  .legend button:hover {
    background: #9cd4ec22;
  }
  .metric {
    margin: 7px 0 6px;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 2px 6px;
  }
  .metric strong {
    font-weight: 600;
    font-size: 23px;
    letter-spacing: -0.4px;
    color: #75ebdd;
  }
  .unit,
  .name,
  .total {
    font-size: 12px;
    color: #bbcbe1;
  }
  .name {
    margin-left: auto;
    max-width: 100%;
  }
  .plot {
    position: relative;
    cursor: crosshair;
    touch-action: pan-y;
  }
  .plot svg {
    width: 100%;
    display: block;
    overflow: visible;
  }
  .plot text {
    font:
      11.5px 'Segoe UI',
      'Microsoft YaHei UI',
      sans-serif;
    fill: #b5c5d9;
  }
  .plot text.bright {
    fill: #8af1dd;
  }
  .plot input {
    position: absolute;
    top: 0;
    bottom: 0;
    height: 100%;
    opacity: 0;
    cursor: crosshair;
    touch-action: pan-y;
  }
  .plot:has(input:focus-visible) {
    outline: 1px solid #75ebdd;
    border-radius: 5px;
  }
  .composition {
    display: flex;
    gap: 12px;
    align-items: center;
  }
  .pie {
    width: 42%;
    max-width: 150px;
    flex-shrink: 0;
    display: block;
    touch-action: pan-y;
  }
  .legend {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 3px;
  }
  .legend button {
    width: 100%;
    display: grid;
    grid-template-columns: 8px 1fr auto;
    text-align: left;
    padding: 6px;
    gap: 6px;
    border-radius: 7px;
    font-size: 12px;
  }
  .legend button.chosen {
    background: #afdaff16;
  }
  .legend i {
    width: 8px;
    height: 8px;
    border-radius: 3px;
  }
  .legend span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .legend b,
  .total b {
    font-weight: 600;
  }
  .total {
    border-top: 1px solid #bed3f126;
    margin-top: 8px;
    padding: 8px 2px 0;
    justify-content: space-between;
  }
  .numbers {
    margin-top: 9px;
    overflow: auto;
    max-height: 240px;
    border-radius: 6px;
  }
  .numbers th,
  .numbers td {
    text-align: right;
    color: inherit;
    white-space: nowrap;
  }
  .numbers th {
    background: #27384e;
    position: sticky;
    top: 0;
  }
  .numbers th:first-child,
  .numbers td:first-child {
    text-align: left;
    white-space: normal;
    word-break: normal;
    overflow-wrap: anywhere;
  }
  @container (max-width: 262px) {
    .composition {
      flex-direction: column;
      gap: 4px;
    }
    .pie {
      width: 62%;
    }
    .legend {
      width: 100%;
    }
  }
</style>
