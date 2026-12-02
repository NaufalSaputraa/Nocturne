export const EQ_BANDS = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;

export interface ParsedEqualizerApo {
  preampDb: number;
  gains: number[];
  filterCount: number;
}

function clamp(val: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, val));
}

function round1(val: number): number {
  return Math.round(val * 10) / 10;
}

/**
 * Parses an Equalizer APO `.txt` / AutoEq parametric or GraphicEQ profile
 * and projects it onto Nocturne's 10 octave equalizer bands (32 Hz .. 16 kHz).
 */
export function parseEqualizerApo(text: string): ParsedEqualizerApo {
  let preampDb = 0;
  const bandTotals = Array.from({ length: EQ_BANDS.length }, () => 0);
  let filterCount = 0;

  const lines = text.split(/\r?\n/);
  for (const rawLine of lines) {
    const line = rawLine.trim();
    if (!line || line.startsWith('#')) continue;

    const preampMatch = line.match(/^Preamp:\s*([+-]?\d+(?:\.\d+)?)\s*dB/i);
    if (preampMatch) {
      const parsed = Number.parseFloat(preampMatch[1]);
      if (Number.isFinite(parsed)) {
        preampDb = clamp(round1(parsed), -12, 12);
      }
      continue;
    }

    const filterMatch = line.match(
      /^Filter\s+\d+:\s+(ON|OFF)\s+(PK|LSC|HSC|LS|HS)\s+Fc\s+([\d.]+)\s*Hz\s+Gain\s+([+-]?[\d.]+)\s*dB(?:\s+Q\s+([\d.]+))?/i,
    );
    if (filterMatch) {
      if (filterMatch[1].toUpperCase() !== 'ON') continue;
      const filterType = filterMatch[2].toUpperCase();
      const fc = Number.parseFloat(filterMatch[3]);
      const gain = Number.parseFloat(filterMatch[4]);
      const q = clamp(Number.parseFloat(filterMatch[5] ?? '1.41') || 1.41, 0.2, 12);
      if (!Number.isFinite(fc) || fc <= 0 || !Number.isFinite(gain)) continue;

      filterCount += 1;
      for (let i = 0; i < EQ_BANDS.length; i += 1) {
        const octaves = Math.log2(EQ_BANDS[i] / fc);
        let weight = 0;
        if (filterType === 'PK') {
          weight = 1 / (1 + Math.pow(octaves * q * 1.35, 2));
        } else if (filterType === 'LSC' || filterType === 'LS') {
          weight = 1 / (1 + Math.exp(octaves * q * 3.0));
        } else {
          weight = 1 / (1 + Math.exp(-octaves * q * 3.0));
        }
        bandTotals[i] += gain * weight;
      }
      continue;
    }

    if (/^GraphicEQ:/i.test(line)) {
      const body = line.replace(/^GraphicEQ:\s*/i, '');
      const points: Array<{ freq: number; gain: number }> = [];
      for (const pair of body.split(';')) {
        const parts = pair.trim().split(/\s+/);
        if (parts.length >= 2) {
          const freq = Number.parseFloat(parts[0]);
          const gain = Number.parseFloat(parts[1]);
          if (Number.isFinite(freq) && freq > 0 && Number.isFinite(gain)) {
            points.push({ freq, gain });
          }
        }
      }
      if (points.length > 0) {
        points.sort((a, b) => a.freq - b.freq);
        filterCount += points.length;
        for (let i = 0; i < EQ_BANDS.length; i += 1) {
          const target = EQ_BANDS[i];
          if (target <= points[0].freq) {
            bandTotals[i] += points[0].gain;
          } else if (target >= points[points.length - 1].freq) {
            bandTotals[i] += points[points.length - 1].gain;
          } else {
            for (let j = 0; j < points.length - 1; j += 1) {
              if (target >= points[j].freq && target <= points[j + 1].freq) {
                const span = Math.log2(points[j + 1].freq / points[j].freq) || 1;
                const t = Math.log2(target / points[j].freq) / span;
                bandTotals[i] += points[j].gain + (points[j + 1].gain - points[j].gain) * t;
                break;
              }
            }
          }
        }
      }
    }
  }

  return {
    preampDb,
    gains: bandTotals.map((g) => clamp(round1(g), -12, 12)),
    filterCount,
  };
}

/**
 * Exports Nocturne's 10-band EQ curve as an Equalizer APO `.txt` preset file.
 */
export function exportEqualizerApo(gains: number[], preampDb?: number): string {
  const normalized = EQ_BANDS.map((_, i) => clamp(round1(gains[i] ?? 0), -12, 12));
  const peakBoost = Math.max(0, ...normalized);
  const effectivePreamp =
    typeof preampDb === 'number' && Number.isFinite(preampDb)
      ? clamp(round1(preampDb), -12, 12)
      : round1(-peakBoost);

  const lines = [
    `# Nocturne 10-Band Equalizer Preset`,
    `Preamp: ${effectivePreamp.toFixed(1)} dB`,
  ];

  EQ_BANDS.forEach((freq, idx) => {
    lines.push(
      `Filter ${idx + 1}: ON PK Fc ${freq} Hz Gain ${normalized[idx].toFixed(1)} dB Q 1.41`,
    );
  });

  return `${lines.join('\n')}\n`;
}

/**
 * Evaluates a smooth interpolated dB response curve across 20 Hz .. 20 kHz
 * and formats it as SVG `polyline` points (`"x1,y1 x2,y2 ..."`).
 */
export function sampleEqResponsePoints(
  gains: number[],
  width: number,
  height: number,
  maxDb = 12,
): string {
  const steps = 48;
  const padY = Math.min(8, height * 0.12);
  const usableHeight = Math.max(1, height - padY * 2);
  const logMin = Math.log10(20);
  const logMax = Math.log10(20000);
  const bandLogs = EQ_BANDS.map((f) => Math.log10(f));

  const coords: string[] = [];
  for (let i = 0; i <= steps; i += 1) {
    const t = i / steps;
    const logF = logMin + t * (logMax - logMin);

    let weightedSum = 0;
    let weightTotal = 0;
    for (let b = 0; b < bandLogs.length; b += 1) {
      const dist = (logF - bandLogs[b]) / 0.24;
      const w = Math.exp(-0.5 * dist * dist);
      weightedSum += (gains[b] ?? 0) * w;
      weightTotal += w;
    }

    const db = clamp(weightTotal > 0 ? weightedSum / weightTotal : 0, -maxDb, maxDb);
    const x = t * width;
    const normY = 0.5 - db / (maxDb * 2);
    const y = padY + normY * usableHeight;
    coords.push(`${x.toFixed(1)},${y.toFixed(1)}`);
  }

  return coords.join(' ');
}
