import { beforeEach, describe, expect, it } from 'vitest';
import { DEFAULT_EQ_GAINS, useNocturneStore } from './useNocturneStore';

describe('useNocturneStore', () => {
  beforeEach(() => {
    useNocturneStore.setState({
      playbackSpeed: 1.0,
      eqGains: [...DEFAULT_EQ_GAINS],
    });
  });

  it('updates playbackSpeed and falls back to 1.0 for invalid values', () => {
    useNocturneStore.getState().setPlaybackSpeed(1.5);
    expect(useNocturneStore.getState().playbackSpeed).toBe(1.5);

    useNocturneStore.getState().setPlaybackSpeed(-2);
    expect(useNocturneStore.getState().playbackSpeed).toBe(1.0);

    useNocturneStore.getState().setPlaybackSpeed(Number.NaN);
    expect(useNocturneStore.getState().playbackSpeed).toBe(1.0);
  });

  it('updates 10-band eqGains and falls back to flat gains when length is invalid', () => {
    const custom = [3, 2, 1, 0, -1, -1, 0, 1, 2, 3];
    useNocturneStore.getState().setEqGains(custom);
    expect(useNocturneStore.getState().eqGains).toEqual(custom);

    useNocturneStore.getState().setEqGains([1, 2, 3]);
    expect(useNocturneStore.getState().eqGains).toEqual(DEFAULT_EQ_GAINS);
  });
});
