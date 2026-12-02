import { describe, expect, it } from 'vitest';
import {
  EQ_BANDS,
  exportEqualizerApo,
  parseEqualizerApo,
  sampleEqResponsePoints,
} from './equalizerApo';

describe('equalizerApo', () => {
  it('parses Equalizer APO Preamp and parametric PK/LSC/HSC filters onto 10 bands', () => {
    const preset = `
# AutoEq Harman Over-Ear
Preamp: -4.2 dB
Filter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.70
Filter 2: ON PK Fc 1000 Hz Gain -3.0 dB Q 1.41
Filter 3: OFF PK Fc 4000 Hz Gain 8.0 dB Q 1.41
Filter 4: ON PK Fc 8000 Hz Gain 4.0 dB Q 1.41
`;
    const parsed = parseEqualizerApo(preset);
    expect(parsed.preampDb).toBe(-4.2);
    expect(parsed.filterCount).toBe(3);
    expect(parsed.gains).toHaveLength(EQ_BANDS.length);
    // Low shelf boosts sub-bass (32Hz = index 0) more than mid-range
    expect(parsed.gains[0]).toBeGreaterThan(3);
    // 1000Hz band (index 5) picks up the -3 dB cut
    expect(parsed.gains[5]).toBeLessThan(-1.5);
    // OFF filter at 4kHz is ignored, 8kHz (index 8) gets boost
    expect(parsed.gains[8]).toBeGreaterThan(2);
  });

  it('roundtrips exported Equalizer APO txt preset', () => {
    const original = [3.5, 2.0, 0.5, -1.0, 0.0, 1.5, 2.5, 1.0, -0.5, 2.0];
    const exported = exportEqualizerApo(original);
    expect(exported).toContain('Preamp: -3.5 dB');
    expect(exported).toContain('Filter 1: ON PK Fc 32 Hz Gain 3.5 dB Q 1.41');
    expect(exported).toContain('Filter 10: ON PK Fc 16000 Hz Gain 2.0 dB Q 1.41');

    const reparsed = parseEqualizerApo(exported);
    expect(reparsed.preampDb).toBe(-3.5);
    expect(reparsed.filterCount).toBe(10);
    // Neighboring octave bell overlap slightly blends adjacent bands while keeping sign & contour
    expect(reparsed.gains[0]).toBeGreaterThan(2.5);
    expect(reparsed.gains[3]).toBeLessThan(0);
  });

  it('generates SVG polyline points across full width and height', () => {
    const points = sampleEqResponsePoints([6, 4, 0, -4, 0, 0, 2, 4, 2, 0], 320, 80);
    const pairs = points.trim().split(' ');
    expect(pairs.length).toBe(49);
    const [firstX] = pairs[0].split(',').map(Number);
    const [lastX] = pairs[pairs.length - 1].split(',').map(Number);
    expect(firstX).toBe(0);
    expect(lastX).toBe(320);
  });
});
