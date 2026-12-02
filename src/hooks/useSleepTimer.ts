import { useCallback, useEffect, useState } from 'react';
import { tauriApi } from '../lib/tauri';

interface UseSleepTimerOptions {
  onPausePlayback: () => void;
  onError: (err: unknown) => void;
  showToast: (message: string, kind?: 'success' | 'info') => void;
}

/**
 * Manages timed and end-of-track sleep timer state and countdown interval.
 */
export function useSleepTimer({
  onPausePlayback,
  onError,
  showToast,
}: UseSleepTimerOptions) {
  const [sleepTimerChoice, setSleepTimerChoice] = useState<'off' | 'end' | 'timed'>('off');
  const [sleepRemainingSec, setSleepRemainingSec] = useState(0);

  useEffect(() => {
    if (sleepTimerChoice !== 'timed') return;
    const timer = window.setInterval(() => {
      setSleepRemainingSec((s) => {
        if (s <= 1) {
          setSleepTimerChoice('off');
          onPausePlayback();
          void tauriApi.togglePlayback().catch(onError);
          showToast('Sleep timer ended — playback paused', 'info');
          return 0;
        }
        return s - 1;
      });
    }, 1000);
    return () => window.clearInterval(timer);
  }, [onError, onPausePlayback, showToast, sleepTimerChoice]);

  const applySleepTimer = useCallback(
    (choice: 'off' | 'end' | number) => {
      if (choice === 'off') {
        setSleepTimerChoice('off');
        setSleepRemainingSec(0);
        showToast('Sleep timer turned off', 'info');
      } else if (choice === 'end') {
        setSleepTimerChoice('end');
        setSleepRemainingSec(0);
        showToast('Playback will pause after this track');
      } else {
        setSleepTimerChoice('timed');
        setSleepRemainingSec(choice * 60);
        showToast(`Sleep timer set for ${choice} minutes`);
      }
    },
    [showToast],
  );

  const sleepTimerLabel =
    sleepTimerChoice === 'end'
      ? 'End'
      : sleepTimerChoice === 'timed' && sleepRemainingSec > 0
        ? `${Math.ceil(sleepRemainingSec / 60)}m`
        : null;

  return {
    sleepTimerChoice,
    setSleepTimerChoice,
    sleepTimerLabel,
    applySleepTimer,
  };
}
