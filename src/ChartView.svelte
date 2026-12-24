<script lang="ts">
  import { tr } from './i18n.svelte';
  import { ChartNoAxesColumn, ChartPie, ChartSpline, Table2 } from 'lucide-svelte';
  import {
    axisLabel,
    axisNames,
    comparison,
    changeLabel,
    curve,
    displayValue,
    scale,
    slices,
  } from './chartGeometry';
  import type { Chart } from './richText';

  let { chart }: { chart: Chart } = $props();
  const id = $props.id();
  let asTable = $state(false);
  let selected = $state<number | undefined>();
  let width = $state(340);
  const bars = $derived(chart.type === 'bar');
  const pie = $derived(chart.type === 'pie');
  const multi = $derived(!!chart.series);
  const rows = $derived(chart.series ?? [{ name: '', values: chart.values }]);
  const values = $derived(rows[0].values);
  const count = $derived(chart.labels.length);
  const comparisonData = $derived(
    chart.type === 'line' && multi ? comparison(rows, chart.unit) : undefined,
  );
  let mode = $state<'raw' | 'change'>();
  const relative = $derived(
    !!comparisonData && (mode ? mode === 'change' : comparisonData.preferChange),
  );
  let hidden = $state<number[]>([]);
  const visible = $derived(rows.map((_, i) => i).filter((i) => !hidden.includes(i)));
  function toggleSeries(index: number) {
    if (hidden.includes(index)) hidden = hidden.filter((i) => i !== index);
    else if (visible.length > 1) hidden = [...hidden, index];
  }
  const active = $derived(
    selected ??
      (chart.type === 'line' ? count - 1 : multi ? 0 : values.indexOf(Math.max(...values))),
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
  const caption = $derived(
    chart.labels[active] +
      ' · ' +
      visible
        .map(
          (i) =>
            rows[i].name +
            ' ' +
            displayValue(rows[i].values[active]) +
            unit +
            (relative && comparisonData
              ? ' ' + changeLabel(comparisonData.changes[i][active])
              : ''),
        )
        .join('，'),
  );
  const plotValues = $derived(
    relative && comparisonData ? comparisonData.changes : rows.map((row) => row.values),
  );
  const axis = $derived(
    scale(
      visible.flatMap((i) => plotValues[i]),
      bars,
    ),
  );
  const ticks = $derived(
    axis.ticks.map((v) => ({
      value: v,
      label: axisLabel(v, axis.ticks[0] - axis.ticks[1]) + (relative ? '%' : ''),
    })),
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
  const barStep = $derived(
    Math.min((step * (multi ? 0.82 : 0.64)) / visible.length, multi ? 28 : 42),
  );
  const barWidth = $derived(visible.length === 1 ? barStep : Math.max(0.5, barStep * 0.86));
  const y = (v: number) => bottom - ((v - axis.low) / (axis.high - axis.low)) * (bottom - top);
  const x = (i: number) => left + (i + (bars ? 0.5 : 0)) * step;
  const lines = $derived(
    visible.map((index) => {
      const points = plotValues[index].map((v, i) => ({ x: x(i), y: y(v) }));
      return { index, points, path: bars || pie ? '' : curve(points), color: colors[index] };
    }),
  );
  const labels = $derived(axisNames(chart.labels, inner, bars));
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
      aria-label={asTable ? tr('返回图表') : tr('查看图表数据')}
      aria-pressed={asTable}
      onclick={() => (asTable = !asTable)}
    >
      {#if !asTable}<Table2 size={13} />{tr('数据')}
      {:else if pie}<ChartPie size={13} />{tr('饼图')}
      {:else if bars}<ChartNoAxesColumn size={13} />{tr('柱状图')}
      {:else}<ChartSpline size={13} />{tr('折线图')}{/if}
    </button>
  </figcaption>
  {#if asTable}
    <div class="numbers">
      <table>
        <thead>
          <tr>
            <th>{chart.type === 'line' ? tr('时间') : tr('类别')}</th>
            {#each rows as row}
              <th>{row.name || tr('数值')}{chart.unit ? ' (' + chart.unit + ')' : ''}</th>
            {/each}
            {#if pie}<th>{tr('占比')}</th>{/if}
          </tr>
        </thead>
        <tbody>
          {#each chart.labels as label, i}
            <tr>
              <td>{label}</td>
              {#each rows as row}
                <td>{displayValue(row.values[i])}</td>
              {/each}
              {#if pie}<td>{percent(i)}</td>{/if}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else}
    {#if multi}
      <div class="comparison">
        <span class="asof">{chart.labels[active]}{unit ? ' · ' + chart.unit : ''}</span>
        {#if comparisonData}
          <div class="modes" role="group" aria-label={tr('纵轴刻度')}>
            <button aria-pressed={!relative} onclick={() => (mode = 'raw')}>{tr('原值')}</button>
            <button aria-pressed={relative} onclick={() => (mode = 'change')}
              >{tr('较起点涨跌')}</button
            >
          </div>
        {/if}
      </div>
      <div class="series-list">
        {#each rows as row, i}
          <button
            class={['series', { off: hidden.includes(i) }]}
            style:--swatch={colors[i]}
            aria-pressed={!hidden.includes(i)}
            aria-label={row.name + '，' + displayValue(row.values[active]) + unit}
            disabled={!hidden.includes(i) && visible.length === 1}
            title={row.name +
              ' · ' +
              (hidden.includes(i)
                ? tr('显示系列')
                : visible.length === 1
                  ? tr('至少显示一个系列')
                  : tr('隐藏系列'))}
            onclick={() => toggleSeries(i)}
          >
            <span class="key"><i></i><b>{row.name}</b></span>
            <strong>{displayValue(row.values[active])}</strong>
            {#if comparisonData}
              <span class="delta">{changeLabel(comparisonData.changes[i][active])}</span>
            {/if}
          </button>
        {/each}
      </div>
    {:else}
      <div class="metric">
        <strong>{displayValue(values[active])}</strong>
        {#if chart.unit}<span class="unit">{chart.unit}</span>{/if}
        <span class="name" title={chart.labels[active]}>{chart.labels[active]}</span>
      </div>
    {/if}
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
      <div class="total">{tr('合计')} <b>{displayValue(sum)}{unit}</b></div>
    {:else}
      <div
        class="plot"
        role="group"
        aria-label={tr('逐项查看')}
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
              stroke={(bars || relative) && tick.value === 0 ? '#889db8' : '#354357'}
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
            {#each lines as line, group}
              {#each line.points as p, i}
                <rect
                  x={p.x + (group - (visible.length - 1) / 2) * barStep - barWidth / 2}
                  y={Math.min(p.y, baseline)}
                  width={barWidth}
                  height={Math.abs(p.y - baseline)}
                  rx={Math.min(4, barWidth / 4)}
                  fill={multi ? line.color : values[i] < 0 ? '#ffa996' : '#68dfcf'}
                  opacity={i === active ? 1 : 0.68}
                />
              {/each}
            {/each}
          {:else}
            {#if !multi}
              <path
                d={lines[0].path + ' L' + right + ',' + bottom + ' L' + left + ',' + bottom + ' Z'}
                fill={'url(#' + id + '-fill)'}
              />
            {/if}
            <line
              x1={x(active)}
              x2={x(active)}
              y1={top}
              y2={bottom}
              stroke="#8cdacb8c"
              stroke-dasharray="3 3"
            />
            {#each lines as line (line.index)}
              <path
                d={line.path}
                fill="none"
                stroke={line.color}
                stroke-width="2.3"
                stroke-linecap="round"
              />
              {#if count <= 16}
                {#each line.points as p}<circle
                    cx={p.x}
                    cy={p.y}
                    r="2.7"
                    fill="#192d3b"
                    stroke={line.color}
                    stroke-width="1.5"
                  />{/each}
              {/if}
              <circle
                cx={x(active)}
                cy={line.points[active].y}
                r="8"
                fill={line.color}
                opacity="0.22"
              />
              <circle
                cx={x(active)}
                cy={line.points[active].y}
                r="4.3"
                fill={line.color}
                stroke="#efffff"
                stroke-width="1.6"
              />
            {/each}
          {/if}
          {#each labels as item}
            <text
              x={Math.max(item.half, Math.min(w - item.half, x(item.index)))}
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
          aria-label={tr('查看图表各项数值')}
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
    text-wrap: balance;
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
  .comparison,
  .modes,
  .key {
    display: flex;
    align-items: center;
  }
  .comparison {
    flex-wrap: wrap;
    justify-content: space-between;
    margin: 10px 0 8px;
    gap: 6px;
    color: #b9c9de;
    font-size: 12px;
  }
  .modes {
    background: #09121f99;
    border-radius: 8px;
    padding: 3px;
  }
  .modes button {
    padding: 3px 8px;
    font-size: 11.5px;
    border-radius: 6px;
  }
  .modes button[aria-pressed='true'] {
    background: #294053;
    box-shadow: 0 1px 3px #0002;
    color: #b3fff2;
    font-weight: 600;
  }
  .series-list {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
    margin: 0 0 9px;
  }
  .series {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 2px 6px;
    border: 1px solid #c5e1ff1f;
    border-radius: 9px;
    padding: 6px 9px;
    background: #c1deff08;
    text-align: left;
  }
  .series:disabled {
    opacity: 1;
    cursor: default;
  }
  .series:not(:disabled):hover {
    background: #bad4f514;
  }
  .series.off {
    opacity: 0.55;
  }
  .series.off .key {
    text-decoration: line-through;
  }
  .key {
    font-size: 12px;
    color: var(--swatch);
    gap: 6px;
    min-width: 0;
  }
  .key b {
    font-weight: 600;
    text-overflow: ellipsis;
    overflow: hidden;
  }
  .key i {
    width: 13px;
    height: 3px;
    border-radius: 4px;
    background: var(--swatch);
    flex: none;
  }
  .delta {
    grid-row: 1;
    grid-column: 2;
    font-size: 12px;
    color: var(--swatch);
    max-width: 9em;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .series strong {
    grid-column: 1/-1;
    font-size: 17px;
    font-weight: 600;
    overflow-wrap: anywhere;
    white-space: normal;
    min-width: 0;
  }
  @container (max-width: 284px) {
    .series-list {
      grid-template-columns: 1fr;
    }
    .series {
      grid-template-columns: minmax(40px, 1fr) auto auto;
      gap: 6px;
    }
    .series strong {
      grid-column: 2;
      font-size: 14px;
    }
    .delta {
      grid-column: 3;
    }
    .comparison {
      font-size: 11px;
    }
    .modes button {
      padding: 3px 5px;
    }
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
    max-height: 275px;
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
    min-width: 52px;
    white-space: normal;
    word-break: normal;
    overflow-wrap: anywhere;
    position: sticky;
    left: 0;
  }
  .numbers td:first-child {
    background: #152338;
  }
  .numbers th:first-child {
    z-index: 1;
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
