import { render } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { pushMockSpectrumFrame, resetSpectrumSnapshot } from '../../lib/audioSpectrum';
import { AudioVisualizer } from './AudioVisualizer';

describe('AudioVisualizer', () => {
  beforeEach(() => {
    resetSpectrumSnapshot();
  });

  it('uses ambient CSS fallback when no live PCM frames are present and switches to live FFT bars when frames arrive', () => {
    const callbacks: FrameRequestCallback[] = [];
    const rafSpy = vi
      .spyOn(window, 'requestAnimationFrame')
      .mockImplementation((cb) => {
        callbacks.push(cb);
        return callbacks.length;
      });
    const cancelSpy = vi.spyOn(window, 'cancelAnimationFrame').mockImplementation(() => {});

    try {
      const { container } = render(<AudioVisualizer isPlaying bars={16} />);
      const root = container.firstElementChild as HTMLElement;
      expect(root).toHaveAttribute('data-spectrum-mode', 'ambient');

      pushMockSpectrumFrame([90, 75, 60, 50, 40, 35, 30, 25, 20, 15, 10, 8, 5, 4, 2, 1]);
      callbacks.at(-1)?.(performance.now());

      expect(root).toHaveAttribute('data-spectrum-mode', 'live');
      const firstBar = root.children[0] as HTMLElement;
      expect(firstBar.style.transform).toContain('scaleY(');
    } finally {
      rafSpy.mockRestore();
      cancelSpy.mockRestore();
    }
  });
});
