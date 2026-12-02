import React, { useRef, useState } from 'react';
import { AudioLines, Download, Upload } from 'lucide-react';
import {
  InteractiveDropdown,
  type DropdownOption,
} from '../../ui/InteractiveDropdown';
import {
  exportEqualizerApo,
  parseEqualizerApo,
  sampleEqResponsePoints,
} from '../../../lib/equalizerApo';
import { isTauriRuntime, tauriApi } from '../../../lib/tauri';
import type { AudioDeviceInfo } from '../../../types/nocturne';
import type { NocturneSettings } from '../SettingsModal';

const EQ_FREQS = ['32', '64', '125', '250', '500', '1k', '2k', '4k', '8k', '16k'];

const ApoControls: React.FC<{
  eqGains: number[];
  onEqChange: (gains: number[]) => void;
}> = ({ eqGains, onEqChange }) => {
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [apoNotice, setApoNotice] = useState<string | null>(null);

  const handleImport = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const text = await file.text();
    const parsed = parseEqualizerApo(text);
    onEqChange(parsed.gains);
    setApoNotice(
      parsed.filterCount > 0
        ? `Imported ${parsed.filterCount} APO filters (preamp ${parsed.preampDb} dB)`
        : 'No APO filters detected in file',
    );
    e.target.value = '';
  };

  const handleExport = () => {
    const text = exportEqualizerApo(eqGains);
    const blob = new Blob([text], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = 'nocturne-eq-apo.txt';
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
    setApoNotice('Exported Equalizer APO .txt');
  };

  return (
    <>
      <input
        ref={fileInputRef}
        type="file"
        accept=".txt,text/plain"
        aria-label="Import Equalizer APO file"
        onChange={(e) => void handleImport(e)}
        className="hidden"
      />
      <button
        type="button"
        onClick={() => fileInputRef.current?.click()}
        title="Import AutoEq / Equalizer APO (.txt)"
        className="inline-flex items-center gap-1 px-2 py-0.5 rounded text-[11px] bg-[#18181B] border border-[#27272A] text-[#A1A1AA] hover:text-white transition-colors"
      >
        <Upload className="w-3 h-3" />
        <span>Import APO</span>
      </button>
      <button
        type="button"
        onClick={handleExport}
        title="Export Equalizer APO (.txt)"
        className="inline-flex items-center gap-1 px-2 py-0.5 rounded text-[11px] bg-[#18181B] border border-[#27272A] text-[#A1A1AA] hover:text-white transition-colors"
      >
        <Download className="w-3 h-3" />
        <span>Export APO</span>
      </button>
      {apoNotice && (
        <span className="text-[10px] text-emerald-400 basis-full text-right">{apoNotice}</span>
      )}
    </>
  );
};

const EqResponseCurve: React.FC<{ eqGains: number[] }> = ({ eqGains }) => {
  const points = sampleEqResponsePoints(eqGains, 360, 64, 12);
  return (
    <div className="w-full h-16 rounded-lg bg-[#0B0B0F] border border-[#27272A]/80 overflow-hidden">
      <svg
        viewBox="0 0 360 64"
        preserveAspectRatio="none"
        className="w-full h-full"
        aria-label="Equalizer frequency response curve"
      >
        <line x1="0" y1="32" x2="360" y2="32" stroke="rgba(255,255,255,0.12)" strokeDasharray="3 3" />
        <polyline
          fill="none"
          stroke="var(--accent-coral)"
          strokeWidth="2"
          strokeLinejoin="round"
          strokeLinecap="round"
          points={points}
        />
      </svg>
    </div>
  );
};

const EQ_PRESETS: Record<string, number[]> = {
  Flat: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  'Bass Boost': [5.5, 4.5, 3.0, 1.5, 0, 0, 0, 0, 0, 0],
  Vocal: [-2, -1, 0, 2, 4, 4.5, 3.5, 2, 0, -1],
  Rock: [4, 3, 1.5, 0, -1, 0, 2, 3.5, 4.5, 4],
  Pop: [-1, 1, 3, 3.5, 2, 0, -1, -1, 1.5, 2.5],
};

const QUALITY_OPTIONS: DropdownOption[] = [
  {
    value: 'auto',
    label: 'Auto • Best Available (with fallback)',
    badge: 'Smart',
    description: 'Prioritizes highest Opus/M4A stream and steps down automatically on failure.',
  },
  {
    value: 'opus_160',
    label: 'High • Opus 160 kbps',
    badge: '48kHz VBR',
    description: 'Recommended balance of clarity and instant stream start.',
  },
  {
    value: 'aac_256',
    label: 'AAC High • M4A 256 kbps',
    badge: 'AAC-LC',
    description: 'Maximum compatibility for offline downloads.',
  },
  {
    value: 'opus_128',
    label: 'Data Saver • Opus 128 kbps',
    badge: 'Low BW',
    description: 'Faster buffering on slower connections.',
  },
];

interface AudioTabProps {
  draft: NocturneSettings;
  setDraft: React.Dispatch<React.SetStateAction<NocturneSettings>>;
  audioDevices: AudioDeviceInfo[];
  playbackSpeed: number;
  eqGains: number[];
  onSpeedChange: (speed: number) => void;
  onEqChange: (gains: number[]) => void;
}

export const AudioTab: React.FC<AudioTabProps> = ({
  draft,
  setDraft,
  audioDevices,
  playbackSpeed,
  eqGains,
  onSpeedChange,
  onEqChange,
}) => {
  return (
    <>
      <InteractiveDropdown
        label="Audio Stream Quality"
        value={draft.audioQuality}
        options={QUALITY_OPTIONS}
        prefixIcon={<AudioLines className="w-4 h-4" />}
        onChange={(audioQuality) => setDraft({ ...draft, audioQuality })}
      />

      <InteractiveDropdown
        label="Audio Output Device"
        value={draft.audioDevice ?? 'auto'}
        options={audioDevices.map((d) => ({
          value: d.name,
          label: d.description || d.name,
          badge: d.name.startsWith('wasapi') ? 'WASAPI' : undefined,
        }))}
        prefixIcon={<AudioLines className="w-4 h-4" />}
        onChange={(audioDevice) => {
          setDraft({ ...draft, audioDevice });
          if (isTauriRuntime()) {
            void tauriApi.setAudioDevice(audioDevice).catch(() => {});
          }
        }}
      />

      <div className="flex items-center justify-between p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">
        <div className="pr-4">
          <p className="text-sm font-medium text-[var(--text-primary)]">Normalize Volume</p>
          <p className="text-xs text-[var(--text-muted)]">
            Balance volume levels automatically across tracks
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-label="Normalize Volume"
          aria-checked={draft.normalizeVolume}
          onClick={() =>
            setDraft({ ...draft, normalizeVolume: !draft.normalizeVolume })
          }
          className={`w-10 h-5 rounded-full p-0.5 transition-colors shrink-0 ${
            draft.normalizeVolume ? 'bg-[var(--accent-coral-fill)]' : 'bg-[var(--bg-elevated)]'
          }`}
        >
          <span
            className={`block w-4 h-4 rounded-full bg-white transition-transform ${
              draft.normalizeVolume ? 'translate-x-5' : 'translate-x-0'
            }`}
          />
        </button>
      </div>

      <div className="flex items-center justify-between p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">
        <div className="pr-4">
          <p className="text-sm font-medium text-[var(--text-primary)]">
            Auto-Skip Non-Music Intros (SponsorBlock)
          </p>
          <p className="text-xs text-[var(--text-muted)]">
            Automatically skip music video intros and non-music segments during playback
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-label="Auto-Skip Non-Music Intros (SponsorBlock)"
          aria-checked={Boolean(draft.sponsorBlockAutoSkip)}
          onClick={() =>
            setDraft({
              ...draft,
              sponsorBlockAutoSkip: !draft.sponsorBlockAutoSkip,
            })
          }
          className={`w-10 h-5 rounded-full p-0.5 transition-colors shrink-0 ${
            draft.sponsorBlockAutoSkip ? 'bg-[var(--accent-coral-fill)]' : 'bg-[var(--bg-elevated)]'
          }`}
        >
          <span
            className={`block w-4 h-4 rounded-full bg-white transition-transform ${
              draft.sponsorBlockAutoSkip ? 'translate-x-5' : 'translate-x-0'
            }`}
          />
        </button>
      </div>

      <div className="p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex flex-col gap-2">
        <div className="flex items-center justify-between">
          <div>
            <span className="text-sm font-medium text-[var(--text-primary)]">
              Track Fade Transition
            </span>
            <span className="text-xs text-[var(--text-muted)] ml-2">
              (Gapless + smooth fade)
            </span>
          </div>
          <span className="text-xs font-mono tabular-nums bg-[var(--bg-elevated)] text-[var(--text-primary)] px-2 py-0.5 rounded">
            {draft.crossfadeSec}s
          </span>
        </div>
        <input
          id="settings-crossfade-sec"
          name="crossfadeSec"
          type="range"
          min={0}
          max={12}
          value={draft.crossfadeSec}
          onChange={(e) =>
            setDraft({ ...draft, crossfadeSec: Number(e.target.value) })
          }
          aria-label="Crossfade Duration"
          className="w-full accent-[var(--accent-coral)] cursor-pointer"
        />
      </div>

      <div className="p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex flex-col gap-2">
        <div className="flex items-center justify-between">
          <span className="text-sm font-medium text-[var(--text-primary)]">Playback Speed</span>
          <span className="text-xs font-mono tabular-nums bg-[var(--bg-elevated)] text-[var(--text-primary)] px-2 py-0.5 rounded">
            {playbackSpeed.toFixed(2)}x
          </span>
        </div>
        <div className="flex items-center gap-2">
          {[0.75, 1.0, 1.25, 1.5, 2.0].map((spd) => (
            <button
              key={spd}
              type="button"
              onClick={() => onSpeedChange(spd)}
              className={`tactile-press px-2 py-1 rounded text-xs font-mono transition-colors ${
                Math.abs(playbackSpeed - spd) < 0.01
                  ? 'bg-[var(--accent-coral-fill)] text-white'
                  : 'bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] border border-[var(--border-subtle)]'
              }`}
            >
              {spd}x
            </button>
          ))}
        </div>
      </div>

      <div className="p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex flex-col gap-3">
        <div className="flex items-center justify-between gap-2 flex-wrap">
          <span className="text-sm font-medium text-[var(--text-primary)]">10-Band Equalizer</span>
          <div className="flex items-center gap-1.5 flex-wrap">
            {Object.entries(EQ_PRESETS).map(([presetName, presetGains]) => (
              <button
                key={presetName}
                type="button"
                onClick={() => onEqChange(presetGains)}
                className="tactile-press px-2 py-0.5 rounded text-[11px] bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors"
              >
                {presetName}
              </button>
            ))}
            <ApoControls eqGains={eqGains} onEqChange={onEqChange} />
          </div>
        </div>
        <EqResponseCurve eqGains={eqGains} />
        <div className="grid grid-cols-10 gap-1.5 items-end pt-1">
          {EQ_FREQS.map((freq, idx) => (
            <div key={freq} className="flex flex-col items-center gap-1">
              <span className="text-[11px] font-mono text-[var(--text-muted)] tabular-nums">
                {eqGains[idx] > 0 ? `+${eqGains[idx].toFixed(0)}` : eqGains[idx].toFixed(0)}
              </span>
              <input
                type="range"
                min={-12}
                max={12}
                step={0.5}
                value={eqGains[idx]}
                aria-label={`EQ ${freq}Hz`}
                onChange={(e) => {
                  const next = [...eqGains];
                  next[idx] = Number(e.target.value);
                  onEqChange(next);
                }}
                className="w-full accent-[var(--accent-coral)] cursor-pointer"
              />
              <span className="text-[11px] font-mono text-[var(--text-secondary)]">{freq}</span>
            </div>
          ))}
        </div>
      </div>
    </>
  );
};
