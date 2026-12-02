import { describe, expect, it } from 'vitest';
import {
  applyThemeAndPalette,
  contrastRatio,
  ensureDarkSurfaceContrast,
  ensureWhiteTextContrast,
  hexToRgb,
  oklchToRgb,
  rgbToHex,
  rgbToOklch,
  sampleCoverPaletteFromImageData,
  THEME_PRESETS,
  type ThemePresetId,
} from './colorExtract';

function makePixels(entries: Array<[[number, number, number], number]>): Uint8ClampedArray {
  const total = entries.reduce((sum, [, count]) => sum + count, 0);
  const data = new Uint8ClampedArray(total * 4);
  let cursor = 0;
  for (const [[r, g, b], count] of entries) {
    for (let i = 0; i < count; i++) {
      data[cursor++] = r;
      data[cursor++] = g;
      data[cursor++] = b;
      data[cursor++] = 255;
    }
  }
  return data;
}

describe('colorExtract', () => {
  it('boosts dark extracted colors to satisfy WCAG AA 4.5:1 contrast on dark surfaces', () => {
    const veryDarkBlue = { r: 15, g: 20, b: 60 };
    const safe = ensureDarkSurfaceContrast(veryDarkBlue, 4.5);
    const ratio = contrastRatio(safe, { r: 20, g: 20, b: 21 });
    expect(ratio).toBeGreaterThanOrEqual(4.5);
    expect(rgbToHex(safe)).toMatch(/^#[0-9a-f]{6}$/i);
  });

  it('roundtrips OKLCH perceptual conversions accurately within gamut', () => {
    const source = { r: 224, g: 82, b: 120 };
    const lch = rgbToOklch(source);
    const roundtrip = oklchToRgb(lch.l, lch.c, lch.h);
    expect(Math.abs(roundtrip.r - source.r)).toBeLessThanOrEqual(2);
    expect(Math.abs(roundtrip.g - source.g)).toBeLessThanOrEqual(2);
    expect(Math.abs(roundtrip.b - source.b)).toBeLessThanOrEqual(2);
  });

  it('extracts primary and runner-up secondary hue via 24-bin clustering', () => {
    const data = makePixels([
      [[220, 40, 40], 600],
      [[40, 120, 220], 300],
      [[120, 120, 120], 100],
    ]);
    const palette = sampleCoverPaletteFromImageData(data);
    expect(palette.isGrayscale).toBe(false);
    expect(palette.primary).not.toBeNull();
    expect(palette.secondary).not.toBeNull();
  });

  it('ignores tiny color specks on mostly grayscale artwork', () => {
    const data = makePixels([
      [[120, 120, 120], 995],
      [[0, 200, 255], 5],
    ]);
    const palette = sampleCoverPaletteFromImageData(data);
    expect(palette.isGrayscale).toBe(true);
    expect(palette.primary).toBeNull();
  });

  it('applies curated and adaptive theme CSS variables onto document root', () => {
    applyThemeAndPalette('catppuccin-mocha');
    expect(document.documentElement.style.getPropertyValue('--bg-canvas')).toBe('#181825');
    expect(document.documentElement.style.getPropertyValue('--accent-coral')).toBe('#CBA6F7');

    applyThemeAndPalette('adaptive-tonal', {
      primary: '#7AA2F7',
      secondary: '#BB9AF7',
      isGrayscale: false,
      lightness: 0.4,
    });
    expect(document.documentElement.style.getPropertyValue('--accent-coral')).toBe('#7AA2F7');
    expect(document.documentElement.style.getPropertyValue('--ambient-c1')).toMatch(/^#[0-9a-f]{6}$/i);
  });

  it('guarantees WCAG AA >= 4.5:1 white-text contrast for accent fills across all presets and bright hues', () => {
    const white = { r: 255, g: 255, b: 255 };
    for (const presetId of Object.keys(THEME_PRESETS) as ThemePresetId[]) {
      applyThemeAndPalette(presetId);
      const fillHex = document.documentElement.style.getPropertyValue('--accent-coral-fill');
      const fillRgb = hexToRgb(fillHex);
      expect(fillRgb).not.toBeNull();
      expect(contrastRatio(fillRgb!, white)).toBeGreaterThanOrEqual(4.5);
    }

    const brightYellowSafe = ensureWhiteTextContrast('#FACC15');
    expect(contrastRatio(hexToRgb(brightYellowSafe)!, white)).toBeGreaterThanOrEqual(4.5);

    applyThemeAndPalette('adaptive-tonal', {
      primary: null,
      secondary: null,
      isGrayscale: true,
      lightness: 0.5,
    });
    const grayFill = document.documentElement.style.getPropertyValue('--accent-coral-fill');
    expect(contrastRatio(hexToRgb(grayFill)!, white)).toBeGreaterThanOrEqual(4.5);
  });
});
