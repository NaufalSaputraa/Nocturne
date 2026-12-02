export interface RgbColor {
  r: number;
  g: number;
  b: number;
}

export interface OklabColor {
  l: number;
  a: number;
  b: number;
}

export interface OklchColor {
  l: number;
  c: number;
  h: number;
}

export interface CoverPalette {
  primary: string | null;
  secondary: string | null;
  isGrayscale: boolean;
  lightness: number;
}

export type ThemePresetId =
  | 'adaptive-tonal'
  | 'adaptive-vibrant'
  | 'nocturne-rose'
  | 'catppuccin-mocha'
  | 'rose-pine'
  | 'tokyo-night';

export interface ThemePresetDefinition {
  id: ThemePresetId;
  label: string;
  description: string;
  adaptive: boolean;
  swatch: [string, string, string];
  canvas: string;
  panel: string;
  surface: string;
  elevated: string;
  activeRow: string;
  borderSubtle: string;
  accent: string;
  accentFill: string;
  accentText: string;
  accentSecondary: string;
}

const DEFAULT_ACCENT = '#F43F5E';
const DEFAULT_SECONDARY = '#FDA4AF';

export const THEME_PRESETS: Record<ThemePresetId, ThemePresetDefinition> = {
  'adaptive-tonal': {
    id: 'adaptive-tonal',
    label: 'Adaptive Tonal',
    description: 'Tints dark surfaces and accents from the active album cover in OKLCH.',
    adaptive: true,
    swatch: ['#151218', '#F43F5E', '#FDA4AF'],
    canvas: '#0E0E12',
    panel: '#111116',
    surface: '#16161B',
    elevated: '#1F1F26',
    activeRow: '#22222A',
    borderSubtle: '#26262E',
    accent: '#F43F5E',
    accentFill: '#E11D48',
    accentText: '#FB7185',
    accentSecondary: '#FDA4AF',
  },
  'adaptive-vibrant': {
    id: 'adaptive-vibrant',
    label: 'Adaptive Vibrant',
    description: 'Pure obsidian surfaces with high-contrast cover accents.',
    adaptive: true,
    swatch: ['#0B0B0E', '#FB7185', '#38BDF8'],
    canvas: '#0B0B0E',
    panel: '#0F0F14',
    surface: '#14141A',
    elevated: '#1D1D25',
    activeRow: '#22222B',
    borderSubtle: '#26262F',
    accent: '#F43F5E',
    accentFill: '#E11D48',
    accentText: '#FB7185',
    accentSecondary: '#38BDF8',
  },
  'nocturne-rose': {
    id: 'nocturne-rose',
    label: 'Nocturne Rose',
    description: 'Signature deep obsidian with rose crimson highlights.',
    adaptive: false,
    swatch: ['#0E0E12', '#F43F5E', '#FB7185'],
    canvas: '#0E0E12',
    panel: '#111116',
    surface: '#16161B',
    elevated: '#1F1F26',
    activeRow: '#22222A',
    borderSubtle: '#26262E',
    accent: '#F43F5E',
    accentFill: '#E11D48',
    accentText: '#FB7185',
    accentSecondary: '#FDA4AF',
  },
  'catppuccin-mocha': {
    id: 'catppuccin-mocha',
    label: 'Catppuccin Mocha',
    description: 'Soothing pastel mauve and sapphire over velvety indigo.',
    adaptive: false,
    swatch: ['#1E1E2E', '#CBA6F7', '#74C7EC'],
    canvas: '#181825',
    panel: '#1E1E2E',
    surface: '#242436',
    elevated: '#313244',
    activeRow: '#383A4E',
    borderSubtle: '#45475A',
    accent: '#CBA6F7',
    accentFill: '#713CE0',
    accentText: '#CBA6F7',
    accentSecondary: '#74C7EC',
  },
  'rose-pine': {
    id: 'rose-pine',
    label: 'Rosé Pine',
    description: 'All-natural pine, soft rosewater, and muted iris.',
    adaptive: false,
    swatch: ['#191724', '#EBBCBA', '#C4A7E7'],
    canvas: '#191724',
    panel: '#1F1D2E',
    surface: '#26233A',
    elevated: '#2E2A45',
    activeRow: '#34304E',
    borderSubtle: '#403D52',
    accent: '#EBBCBA',
    accentFill: '#A84A5C',
    accentText: '#EBBCBA',
    accentSecondary: '#C4A7E7',
  },
  'tokyo-night': {
    id: 'tokyo-night',
    label: 'Tokyo Night',
    description: 'Clean nocturnal neon inspired by Tokyo city lights.',
    adaptive: false,
    swatch: ['#1A1B26', '#7AA2F7', '#BB9AF7'],
    canvas: '#16161E',
    panel: '#1A1B26',
    surface: '#24283B',
    elevated: '#292E42',
    activeRow: '#313750',
    borderSubtle: '#3B4261',
    accent: '#7AA2F7',
    accentFill: '#3B66D6',
    accentText: '#7AA2F7',
    accentSecondary: '#BB9AF7',
  },
};

function clamp(v: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, v));
}

function srgbToLinear(c: number): number {
  const s = c / 255;
  return s <= 0.04045 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
}

function linearToSrgb(v: number): number {
  const clamped = clamp(v, 0, 1);
  return clamped <= 0.0031308
    ? 12.92 * clamped
    : 1.055 * Math.pow(clamped, 1 / 2.4) - 0.055;
}

/** Computes WCAG 2.1 relative luminance in `[0, 1]`. */
export function relativeLuminance({ r, g, b }: RgbColor): number {
  return 0.2126 * srgbToLinear(r) + 0.7152 * srgbToLinear(g) + 0.0722 * srgbToLinear(b);
}

/** Computes WCAG 2.1 contrast ratio between two RGB colors. */
export function contrastRatio(a: RgbColor, b: RgbColor): number {
  const la = relativeLuminance(a);
  const lb = relativeLuminance(b);
  const lighter = Math.max(la, lb);
  const darker = Math.min(la, lb);
  return (lighter + 0.05) / (darker + 0.05);
}

export function hexToRgb(hex: string): RgbColor | null {
  const clean = hex.trim().replace(/^#/, '');
  if (clean.length !== 6) return null;
  const num = Number.parseInt(clean, 16);
  if (!Number.isFinite(num)) return null;
  return {
    r: (num >> 16) & 0xff,
    g: (num >> 8) & 0xff,
    b: num & 0xff,
  };
}

/** Converts sRGB `[0..255]` into perceptual OKLab coordinates. */
export function rgbToOklab({ r, g, b }: RgbColor): OklabColor {
  const lr = srgbToLinear(r);
  const lg = srgbToLinear(g);
  const lb = srgbToLinear(b);

  const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
  const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
  const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);

  return {
    l: 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    a: 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    b: 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  };
}

/** Converts perceptual OKLab into linear sRGB `[0..1]`. */
export function oklabToLinearRgb(
  l: number,
  a: number,
  b: number,
): { r: number; g: number; b: number } {
  const lc = l + 0.3963377774 * a + 0.2158037573 * b;
  const mc = l - 0.1055613458 * a - 0.0638541728 * b;
  const sc = l - 0.0894841775 * a - 1.291485548 * b;

  const l3 = lc * lc * lc;
  const m3 = mc * mc * mc;
  const s3 = sc * sc * sc;

  return {
    r: 4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3,
    g: -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3,
    b: -0.0041960863 * l3 - 0.7034186147 * m3 + 1.707614701 * s3,
  };
}

function inSrgbGamut(r: number, g: number, b: number): boolean {
  const eps = 1e-4;
  return r >= -eps && r <= 1 + eps && g >= -eps && g <= 1 + eps && b >= -eps && b <= 1 + eps;
}

/** Converts sRGB `[0..255]` into OKLCH (`l` in `[0,1]`, `c` >= 0, `h` in `[0,360)`). */
export function rgbToOklch(color: RgbColor): OklchColor {
  const { l, a, b } = rgbToOklab(color);
  const c = Math.hypot(a, b);
  let h = (Math.atan2(b, a) * 180) / Math.PI;
  if (h < 0) h += 360;
  return { l, c, h };
}

/** Converts OKLCH into sRGB `[0..255]` using 20-step binary search gamut clipping. */
export function oklchToRgb(l: number, c: number, h: number): RgbColor {
  if (l <= 0) return { r: 0, g: 0, b: 0 };
  if (l >= 1) return { r: 255, g: 255, b: 255 };

  const rad = (h * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);

  let rgb = oklabToLinearRgb(l, c * cos, c * sin);
  if (!inSrgbGamut(rgb.r, rgb.g, rgb.b)) {
    let lo = 0;
    let hi = Math.max(0, c);
    for (let i = 0; i < 20; i++) {
      const mid = (lo + hi) * 0.5;
      const cand = oklabToLinearRgb(l, mid * cos, mid * sin);
      if (inSrgbGamut(cand.r, cand.g, cand.b)) {
        lo = mid;
      } else {
        hi = mid;
      }
    }
    rgb = oklabToLinearRgb(l, lo * cos, lo * sin);
  }

  return {
    r: Math.round(linearToSrgb(rgb.r) * 255),
    g: Math.round(linearToSrgb(rgb.g) * 255),
    b: Math.round(linearToSrgb(rgb.b) * 255),
  };
}

/**
 * Ensures an extracted RGB accent meets at least `minContrast` (default 4.5:1 WCAG AA)
 * against Nocturne's dark surface (`#141415`), stepping OKLCH lightness upward to preserve hue.
 */
export function ensureDarkSurfaceContrast(
  color: RgbColor,
  minContrast = 4.5,
  surfaceBg: RgbColor = { r: 20, g: 20, b: 21 },
): RgbColor {
  if (contrastRatio(color, surfaceBg) >= minContrast) {
    return color;
  }
  const oklch = rgbToOklch(color);
  for (let step = 1; step <= 24; step++) {
    const t = step / 24;
    const candidateL = clamp(oklch.l + (0.96 - oklch.l) * t, 0, 1);
    const candidate = oklchToRgb(candidateL, oklch.c, oklch.h);
    if (contrastRatio(candidate, surfaceBg) >= minContrast) {
      return candidate;
    }
  }
  return { r: 251, g: 113, b: 133 };
}

/**
 * Ensures an accent fill color used behind white (`#FFFFFF`) text satisfies at least
 * `minContrast` (default 4.55:1 WCAG AA) by stepping OKLCH lightness downward while preserving hue.
 */
export function ensureWhiteTextContrast(
  hexColor: string,
  minContrast = 4.55,
): string {
  const rgb = hexToRgb(hexColor);
  if (!rgb) return '#E11D48';
  const white: RgbColor = { r: 255, g: 255, b: 255 };
  if (contrastRatio(rgb, white) >= minContrast) {
    return hexColor;
  }
  const oklch = rgbToOklch(rgb);
  for (let step = 1; step <= 24; step++) {
    const t = step / 24;
    const candidateL = clamp(oklch.l - (oklch.l - 0.24) * t, 0.2, 0.9);
    const candidate = oklchToRgb(candidateL, oklch.c, oklch.h);
    if (contrastRatio(candidate, white) >= minContrast) {
      return rgbToHex(candidate);
    }
  }
  return '#E11D48';
}

export function rgbToHex({ r, g, b }: RgbColor): string {
  const toHex = (n: number) => clamp(Math.round(n), 0, 255).toString(16).padStart(2, '0');
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

function rgbToHsl(r: number, g: number, b: number): { h: number; s: number; l: number } {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) * 0.5;
  if (max === min) {
    return { h: 0, s: 0, l };
  }
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === rn) {
    h = (gn - bn) / d + (gn < bn ? 6 : 0);
  } else if (max === gn) {
    h = (bn - rn) / d + 2;
  } else {
    h = (rn - gn) / d + 4;
  }
  h /= 6;
  return { h, s, l };
}

function hslToRgb(h: number, s: number, l: number): RgbColor {
  const hue = ((h % 1) + 1) % 1;
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((hue * 6) % 2) - 1));
  const m = l - c * 0.5;
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  const sector = hue * 6;
  if (sector < 1) {
    r1 = c;
    g1 = x;
  } else if (sector < 2) {
    r1 = x;
    g1 = c;
  } else if (sector < 3) {
    g1 = c;
    b1 = x;
  } else if (sector < 4) {
    g1 = x;
    b1 = c;
  } else if (sector < 5) {
    r1 = x;
    b1 = c;
  } else {
    r1 = c;
    b1 = x;
  }
  return {
    r: Math.round((r1 + m) * 255),
    g: Math.round((g1 + m) * 255),
    b: Math.round((b1 + m) * 255),
  };
}

interface HueBin {
  weight: number;
  count: number;
  x: number;
  y: number;
  saturation: number;
  lightness: number;
}

function emptyBin(): HueBin {
  return { weight: 0, count: 0, x: 0, y: 0, saturation: 0, lightness: 0 };
}

function addBin(bin: HueBin, h: number, s: number, l: number, weight: number): void {
  const angle = h * Math.PI * 2;
  bin.weight += weight;
  bin.count += 1;
  bin.x += Math.cos(angle) * weight;
  bin.y += Math.sin(angle) * weight;
  bin.saturation += s * weight;
  bin.lightness += l * weight;
}

function mergeBins(a: HueBin, b: HueBin): HueBin {
  return {
    weight: a.weight + b.weight,
    count: a.count + b.count,
    x: a.x + b.x,
    y: a.y + b.y,
    saturation: a.saturation + b.saturation,
    lightness: a.lightness + b.lightness,
  };
}

function binColor(bin: HueBin): RgbColor | null {
  if (bin.weight <= 0) return null;
  let h = Math.atan2(bin.y, bin.x) / (Math.PI * 2);
  if (h < 0) h += 1;
  const s = clamp(bin.saturation / bin.weight, 0, 1);
  const l = clamp(bin.lightness / bin.weight, 0, 1);
  return hslToRgb(h, s, l);
}

/**
 * Samples RGBA image pixels into a 24-bin circular hue histogram (Sonora `palette.rs` algorithm)
 * to extract a primary and runner-up secondary accent while rejecting grayscale specks.
 */
export function sampleCoverPaletteFromImageData(
  data: Uint8ClampedArray | number[],
): CoverPalette {
  const BINS = 24;
  const SAMPLES = 6000;
  const MIN_ALPHA = 128;
  const MIN_SATURATION = 0.14;
  const MIN_LIGHTNESS = 0.1;
  const MAX_LIGHTNESS = 0.94;
  const MIN_SHARE = 0.01;
  const SECONDARY_SHARE = 0.02;
  const SECONDARY_GAP = 3;
  const SECONDARY_HUE_DIFF = 0.05;

  const pixelCount = Math.floor(data.length / 4);
  if (pixelCount === 0) {
    return { primary: null, secondary: null, isGrayscale: true, lightness: 0.15 };
  }

  const stride = Math.max(1, Math.floor(pixelCount / SAMPLES));
  const bins: HueBin[] = Array.from({ length: BINS }, emptyBin);
  let sampled = 0;
  let lightnessSum = 0;

  for (let p = 0; p < pixelCount; p += stride) {
    const offset = p * 4;
    const alpha = data[offset + 3];
    if (alpha < MIN_ALPHA) continue;

    const r = data[offset];
    const g = data[offset + 1];
    const b = data[offset + 2];
    const { h, s, l } = rgbToHsl(r, g, b);
    sampled += 1;
    lightnessSum += l;

    if (s < MIN_SATURATION || l < MIN_LIGHTNESS || l > MAX_LIGHTNESS) {
      continue;
    }

    const index = Math.min(BINS - 1, Math.floor(h * BINS));
    const weight = s * (0.3 + 0.7 * l);
    addBin(bins[index], h, s, l, weight);
  }

  const meanLightness = sampled > 0 ? lightnessSum / sampled : 0.15;
  if (sampled === 0) {
    return { primary: null, secondary: null, isGrayscale: true, lightness: meanLightness };
  }

  const clusterScore = (idx: number) =>
    bins[idx].weight +
    (bins[(idx + BINS - 1) % BINS].weight + bins[(idx + 1) % BINS].weight) * 0.5;

  const clusterCount = (idx: number) =>
    bins[idx].count +
    bins[(idx + BINS - 1) % BINS].count +
    bins[(idx + 1) % BINS].count;

  let peakIdx = -1;
  let peakScore = 0;
  for (let i = 0; i < BINS; i++) {
    const sc = clusterScore(i);
    if (sc > peakScore) {
      peakScore = sc;
      peakIdx = i;
    }
  }

  const minPrimaryPixels = Math.max(2, sampled * MIN_SHARE);
  const minPrimaryWeight = Math.max(0.5, sampled * MIN_SHARE);
  if (
    peakIdx < 0 ||
    peakScore < minPrimaryWeight ||
    clusterCount(peakIdx) < minPrimaryPixels
  ) {
    return { primary: null, secondary: null, isGrayscale: true, lightness: meanLightness };
  }

  const primaryCluster = mergeBins(
    bins[peakIdx],
    mergeBins(bins[(peakIdx + BINS - 1) % BINS], bins[(peakIdx + 1) % BINS]),
  );
  const rawPrimary = binColor(primaryCluster);
  if (!rawPrimary) {
    return { primary: null, secondary: null, isGrayscale: true, lightness: meanLightness };
  }

  const primaryOklch = rgbToOklch(rawPrimary);
  const tunedPrimary = ensureDarkSurfaceContrast(
    oklchToRgb(
      clamp(primaryOklch.l, 0.72, 0.82),
      clamp(primaryOklch.c, 0.14, 0.2),
      primaryOklch.h,
    ),
    4.5,
  );
  const primaryHex = rgbToHex(tunedPrimary);

  let runnerIdx = -1;
  let runnerScore = 0;
  const minSecondaryWeight = Math.max(1.0, sampled * SECONDARY_SHARE);
  for (let i = 0; i < BINS; i++) {
    const diff = Math.abs(i - peakIdx);
    const circularGap = Math.min(diff, BINS - diff);
    if (circularGap < SECONDARY_GAP) continue;
    const sc = clusterScore(i);
    if (sc >= minSecondaryWeight && sc > runnerScore) {
      runnerScore = sc;
      runnerIdx = i;
    }
  }

  let secondaryHex: string | null = null;
  if (runnerIdx >= 0) {
    const secCluster = mergeBins(
      bins[runnerIdx],
      mergeBins(bins[(runnerIdx + BINS - 1) % BINS], bins[(runnerIdx + 1) % BINS]),
    );
    const rawSec = binColor(secCluster);
    if (rawSec) {
      const secHsl = rgbToHsl(rawSec.r, rawSec.g, rawSec.b);
      const priHsl = rgbToHsl(rawPrimary.r, rawPrimary.g, rawPrimary.b);
      const hueDist = Math.min(
        Math.abs(secHsl.h - priHsl.h),
        1 - Math.abs(secHsl.h - priHsl.h),
      );
      if (hueDist >= SECONDARY_HUE_DIFF) {
        const secOklch = rgbToOklch(rawSec);
        secondaryHex = rgbToHex(
          ensureDarkSurfaceContrast(
            oklchToRgb(
              clamp(secOklch.l, 0.7, 0.8),
              clamp(secOklch.c, 0.12, 0.18),
              secOklch.h,
            ),
            4.5,
          ),
        );
      }
    }
  }

  return {
    primary: primaryHex,
    secondary: secondaryHex,
    isGrayscale: false,
    lightness: meanLightness,
  };
}

/** Deterministic vibrant fallback palette when an external CDN blocks canvas CORS. */
export function fallbackAccentFromUrl(src: string): string {
  let hash = 2166136261;
  for (let i = 0; i < src.length; i++) {
    hash ^= src.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  const hue = Math.abs(hash) % 360;
  return rgbToHex(ensureDarkSurfaceContrast(oklchToRgb(0.74, 0.16, hue), 4.5));
}

function deriveHarmoniousSecondary(primaryHex: string): string {
  const rgb = hexToRgb(primaryHex);
  if (!rgb) return DEFAULT_SECONDARY;
  const oklch = rgbToOklch(rgb);
  const rotatedHue = (oklch.h + 38) % 360;
  return rgbToHex(ensureDarkSurfaceContrast(oklchToRgb(0.74, 0.14, rotatedHue), 4.5));
}

function buildAmbientColors(
  primaryHex: string,
  secondaryHex: string,
): [string, string, string, string, string] {
  const pRgb = hexToRgb(primaryHex) ?? { r: 244, g: 63, b: 94 };
  const sRgb = hexToRgb(secondaryHex) ?? { r: 168, g: 85, b: 247 };
  const p = rgbToOklch(pRgb);
  const s = rgbToOklch(sRgb);

  const c1 = rgbToHex(oklchToRgb(0.46, clamp(p.c, 0.12, 0.18), p.h));
  const c2 = rgbToHex(oklchToRgb(0.56, clamp(p.c * 0.9, 0.1, 0.16), (p.h + 12) % 360));
  const c3 = rgbToHex(oklchToRgb(0.44, clamp(s.c, 0.1, 0.16), s.h));
  const c4 = rgbToHex(oklchToRgb(0.32, clamp(p.c * 0.85, 0.08, 0.15), (p.h + 345) % 360));
  const c5 = rgbToHex(oklchToRgb(0.28, clamp(s.c * 0.8, 0.06, 0.14), (s.h + 20) % 360));
  return [c1, c2, c3, c4, c5];
}

/** Applies an accent color (or resets to default Nocturne coral) to root CSS variables. */
export function applyAccentCssVars(hexColor?: string | null): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  if (!hexColor) {
    root.style.setProperty('--accent-coral', DEFAULT_ACCENT);
    root.style.setProperty('--accent-coral-fill', '#E11D48');
    root.style.setProperty('--accent-coral-text', '#FB7185');
    root.style.setProperty('--accent-coral-glow', 'rgba(244, 63, 94, 0.14)');
    root.style.setProperty('--accent-secondary', DEFAULT_SECONDARY);
    return;
  }
  const rgb = hexToRgb(hexColor);
  const rawFill = rgb
    ? rgbToHex(oklchToRgb(0.62, clamp(rgbToOklch(rgb).c, 0.14, 0.2), rgbToOklch(rgb).h))
    : hexColor;
  const fill = ensureWhiteTextContrast(rawFill);
  const secondary = deriveHarmoniousSecondary(hexColor);
  root.style.setProperty('--accent-coral', hexColor);
  root.style.setProperty('--accent-coral-fill', fill);
  root.style.setProperty('--accent-coral-text', hexColor);
  root.style.setProperty('--accent-coral-glow', `${hexColor}24`);
  root.style.setProperty('--accent-secondary', secondary);
}

/**
 * Applies either a curated theme preset or an OKLCH-generated adaptive palette from cover art
 * across surfaces, accents, and 5-color ambient mesh CSS variables.
 */
export function applyThemeAndPalette(
  presetId: ThemePresetId = 'adaptive-tonal',
  palette?: CoverPalette | null,
): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  const preset = THEME_PRESETS[presetId] ?? THEME_PRESETS['adaptive-tonal'];

  let canvas = preset.canvas;
  let panel = preset.panel;
  let surface = preset.surface;
  let elevated = preset.elevated;
  let activeRow = preset.activeRow;
  let borderSubtle = preset.borderSubtle;
  let accent = preset.accent;
  let accentFill = ensureWhiteTextContrast(preset.accentFill);
  let accentText = preset.accentText;
  let accentSecondary = preset.accentSecondary;

  if (preset.adaptive && palette) {
    if (palette.isGrayscale || !palette.primary) {
      accent = '#E4E4E7';
      accentFill = '#52525B';
      accentText = '#FAFAFA';
      accentSecondary = '#71717A';
    } else {
      accent = palette.primary;
      accentText = palette.primary;
      const pRgb = hexToRgb(palette.primary);
      const pOklch = pRgb ? rgbToOklch(pRgb) : { l: 0.72, c: 0.15, h: 350 };
      const rawFill = rgbToHex(oklchToRgb(0.62, clamp(pOklch.c, 0.14, 0.2), pOklch.h));
      accentFill = ensureWhiteTextContrast(rawFill);
      accentSecondary = palette.secondary ?? deriveHarmoniousSecondary(palette.primary);

      if (presetId === 'adaptive-tonal') {
        const h = pOklch.h;
        canvas = rgbToHex(oklchToRgb(0.162, 0.01, h));
        panel = rgbToHex(oklchToRgb(0.18, 0.012, h));
        surface = rgbToHex(oklchToRgb(0.205, 0.014, h));
        elevated = rgbToHex(oklchToRgb(0.24, 0.016, h));
        activeRow = rgbToHex(oklchToRgb(0.26, 0.018, h));
        borderSubtle = rgbToHex(oklchToRgb(0.285, 0.018, h));
      }
    }
  }

  root.style.setProperty('--bg-canvas', canvas);
  root.style.setProperty('--bg-panel', panel);
  root.style.setProperty('--bg-surface', surface);
  root.style.setProperty('--bg-elevated', elevated);
  root.style.setProperty('--bg-active-row', activeRow);
  root.style.setProperty('--border-subtle', borderSubtle);
  root.style.setProperty('--accent-coral', accent);
  root.style.setProperty('--accent-coral-fill', accentFill);
  root.style.setProperty('--accent-coral-text', accentText);
  root.style.setProperty('--accent-coral-glow', `${accent}24`);
  root.style.setProperty('--accent-secondary', accentSecondary);

  const [c1, c2, c3, c4, c5] = buildAmbientColors(accent, accentSecondary);
  root.style.setProperty('--ambient-c1', c1);
  root.style.setProperty('--ambient-c2', c2);
  root.style.setProperty('--ambient-c3', c3);
  root.style.setProperty('--ambient-c4', c4);
  root.style.setProperty('--ambient-c5', c5);
}

const MAX_PALETTE_CACHE = 64;
const paletteCache = new Map<string, CoverPalette>();
const inflightPalettes = new Map<string, Promise<CoverPalette>>();

function cachePalette(src: string, palette: CoverPalette): CoverPalette {
  if (paletteCache.size >= MAX_PALETTE_CACHE) {
    const oldest = paletteCache.keys().next().value;
    if (oldest) paletteCache.delete(oldest);
  }
  paletteCache.set(src, palette);
  return palette;
}

/**
 * Extracts primary & secondary OKLCH-normalized colors from artwork using a 32x32 canvas
 * and 24-bin hue clustering, with LRU caching for instant replay/lookahead.
 */
export async function extractPaletteFromArtwork(src: string): Promise<CoverPalette> {
  if (!src || typeof document === 'undefined') {
    return { primary: null, secondary: null, isGrayscale: true, lightness: 0.15 };
  }
  const hit = paletteCache.get(src);
  if (hit) return hit;
  const inflight = inflightPalettes.get(src);
  if (inflight) return inflight;

  const task = new Promise<CoverPalette>((resolve) => {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      try {
        const canvas = document.createElement('canvas');
        canvas.width = 32;
        canvas.height = 32;
        const ctx = canvas.getContext('2d');
        if (!ctx) {
          resolve(
            cachePalette(src, {
              primary: fallbackAccentFromUrl(src),
              secondary: null,
              isGrayscale: false,
              lightness: 0.25,
            }),
          );
          return;
        }
        ctx.drawImage(img, 0, 0, 32, 32);
        const data = ctx.getImageData(0, 0, 32, 32).data;
        const sampled = sampleCoverPaletteFromImageData(data);
        resolve(cachePalette(src, sampled));
      } catch {
        const primary = fallbackAccentFromUrl(src);
        resolve(
          cachePalette(src, {
            primary,
            secondary: deriveHarmoniousSecondary(primary),
            isGrayscale: false,
            lightness: 0.25,
          }),
        );
      }
    };
    img.onerror = () => {
      const primary = fallbackAccentFromUrl(src);
      resolve(
        cachePalette(src, {
          primary,
          secondary: deriveHarmoniousSecondary(primary),
          isGrayscale: false,
          lightness: 0.25,
        }),
      );
    };
    img.src = src;
  }).finally(() => {
    inflightPalettes.delete(src);
  });

  inflightPalettes.set(src, task);
  return task;
}

/** Look-ahead pre-sampler for the next queued track's artwork so color shifts land at 0ms. */
export function prefetchArtworkPalette(src?: string | null): void {
  if (!src || typeof document === 'undefined' || paletteCache.has(src)) return;
  void extractPaletteFromArtwork(src);
}

/**
 * Extracts a vibrant WCAG-AA-compliant accent color from an image URL using an offscreen
 * canvas. Falls back to `null` if CORS or image decoding fails.
 */
export async function extractAccentFromArtwork(src: string): Promise<string | null> {
  if (!src || typeof document === 'undefined') return null;
  const palette = await extractPaletteFromArtwork(src);
  return palette.primary;
}
