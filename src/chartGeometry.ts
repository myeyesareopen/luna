// SVG coordinates use the actual card width in CSS pixels.
export type Point = { x: number; y: number };

// Each series keeps its own first observation as a fixed baseline when scrubbing.
export function comparison(series: { values: number[] }[], unit: string) {
  if (
    series.length < 2 ||
    /%|％|百分|百分点/.test(unit) ||
    series.some((row) => row.values[0] <= 0 || row.values.some((v) => v < 0))
  )
    return;
  const first = series.map((row) => row.values[0]);
  return {
    preferChange: Math.max(...first) >= 3 * Math.min(...first),
    changes: series.map((row) =>
      row.values.map((n) => ((n - row.values[0]) / row.values[0]) * 100),
    ),
  };
}

export function changeLabel(n: number) {
  if (Math.abs(n) >= 1e5 || (n !== 0 && Math.abs(n) < 0.005))
    return (n > 0 ? '+' : '') + n.toExponential(2) + '%';
  return (
    (n > 0 ? '+' : '') +
    n.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 }) +
    '%'
  );
}

export function scale(values: number[], bars: boolean) {
  let min = Math.min(...values);
  let max = Math.max(...values);
  if (bars) {
    min = Math.min(min, 0);
    max = Math.max(max, 0);
  }
  if (min === max) {
    const margin = Math.abs(min) * 0.05 || 1;
    if (!bars) min -= margin;
    max += margin;
  }
  const span = max - min;
  const power = 10 ** Math.floor(Math.log10(span / 4));
  const step = ([1, 2, 2.5, 5, 10].find((k) => k * power >= span / 4) ?? 10) * power;
  // When the data vary by only a few ULPs, avoid repeated or non-finite ticks.
  const first = Math.floor(min / step);
  const last = Math.ceil(max / step);
  const low = Math.min(min, first * step);
  const high = Math.max(max, last * step);
  const ticks = Array.from({ length: Math.min(8, last - first + 1) }, (_, i) => (first + i) * step);
  return { low, high, ticks: [...new Set(ticks)].reverse() };
}

// Monotone cubic segments keep extrema at the actual samples, without overshoot.
export function curve(points: Point[]) {
  const slopes = points.slice(1).map((point, i) => point.y - points[i].y);
  const tangents = points.map((_, i) => {
    if (i === 0) return slopes[0];
    if (i === points.length - 1) return slopes[i - 1];
    const a = slopes[i - 1],
      b = slopes[i];
    return a * b <= 0 ? 0 : (2 * a * b) / (a + b);
  });
  let path = 'M' + points[0].x + ',' + points[0].y;
  for (let i = 1; i < points.length; i++) {
    const a = points[i - 1],
      b = points[i],
      dx = (b.x - a.x) / 3;
    path +=
      ' C' +
      (a.x + dx) +
      ',' +
      (a.y + tangents[i - 1] / 3) +
      ' ' +
      (b.x - dx) +
      ',' +
      (b.y - tangents[i] / 3) +
      ' ' +
      b.x +
      ',' +
      b.y;
  }
  return path;
}

export function slices(values: number[]) {
  const total = values.reduce((a, b) => a + b, 0);
  const xy = (fraction: number) =>
    [60 + 55 * Math.sin(fraction * Math.PI * 2), 60 - 55 * Math.cos(fraction * Math.PI * 2)].join(
      ',',
    );
  let start = 0;
  return values.map((value) => {
    const fraction = value / total;
    const end = start + fraction;
    const path =
      fraction === 0
        ? ''
        : fraction === 1
          ? 'M60,5 A55,55 0 1 1 60,115 A55,55 0 1 1 60,5 Z'
          : 'M60,60 L' +
            xy(start) +
            ' A55,55 0 ' +
            (fraction > 0.5 ? 1 : 0) +
            ' 1 ' +
            xy(end) +
            ' Z';
    start = end;
    return { path, fraction };
  });
}

export function axisLabel(value: number, step: number) {
  if (value === 0) return '0';
  if (Math.abs(value) >= 1e8 || Math.abs(value) < 1e-4)
    return Number(value.toPrecision(4)).toExponential();
  const digits = Math.max(0, Math.min(10, 1 - Math.floor(Math.log10(step))));
  return value.toLocaleString('en-US', { maximumFractionDigits: digits });
}

export function displayValue(value: number) {
  if (Math.abs(value) >= 1e15 || (value !== 0 && Math.abs(value) < 1e-8)) return value.toString();
  return value.toLocaleString('en-US', { maximumFractionDigits: 14 });
}

export function axisNames(labels: string[], width: number, bars: boolean) {
  const step = width / (bars ? labels.length : Math.max(1, labels.length - 1));
  const stride = Math.max(1, Math.ceil(42 / step));
  const count = labels.length === 1 ? 1 : Math.max(2, 1 + Math.floor((labels.length - 1) / stride));
  const budget = Math.min(93, step * stride);
  return Array.from({ length: count }, (_, i) => {
    const index = count === 1 ? 0 : Math.round((i * (labels.length - 1)) / (count - 1));
    const text = labels[index].replace(/^\d{4}[-/](\d\d?)[-/](\d\d?)$/, '$1/$2');
    let short = '',
      used = 0;
    for (const c of text) {
      used += c.charCodeAt(0) > 127 ? 12 : 6.5;
      if (used > budget - 4) {
        short = Array.from(short).slice(0, -1).join('') + '…';
        break;
      }
      short += c;
    }
    return { index, short, half: Math.min(used, budget) / 2 };
  });
}
