import React from 'react';
import { Palette } from 'lucide-react';
import { THEME_PRESETS, type ThemePresetId } from '../../../lib/colorExtract';
import { useI18n } from '../../../lib/i18n';
import type { NocturneSettings } from '../SettingsModal';

interface AppearanceTabProps {
  draft: NocturneSettings;
  setDraft: React.Dispatch<React.SetStateAction<NocturneSettings>>;
}

export const AppearanceTab: React.FC<AppearanceTabProps> = ({ draft, setDraft }) => {
  const { language, setLanguage, t } = useI18n();

  return (
    <>
      <div className="p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex flex-col gap-3">
        <div className="flex items-center gap-2">
          <Palette className="w-4 h-4 text-[var(--accent-coral-text)]" />
          <div>
            <p className="text-sm font-medium text-[var(--text-primary)]">{t('settings.appearance.themeTitle')}</p>
            <p className="text-xs text-[var(--text-muted)]">
              {t('settings.appearance.themeDesc')}
            </p>
          </div>
        </div>
        <div className="grid grid-cols-2 sm:grid-cols-3 gap-2">
          {(Object.keys(THEME_PRESETS) as ThemePresetId[]).map((presetId) => {
            const preset = THEME_PRESETS[presetId];
            const active =
              (draft.themePreset ??
                (draft.adaptiveAccent === false ? 'nocturne-rose' : 'adaptive-tonal')) ===
              presetId;
            return (
              <button
                key={presetId}
                type="button"
                onClick={() =>
                  setDraft({
                    ...draft,
                    themePreset: presetId,
                    adaptiveAccent: preset.adaptive,
                  })
                }
                className={`p-2.5 rounded-lg border text-left transition-all tactile-press focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] ${
                  active
                    ? 'bg-[var(--bg-active-row)] border-[var(--accent-coral)] text-[var(--text-primary)]'
                    : 'bg-[var(--bg-surface)] border-[var(--border-subtle)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                }`}
              >
                <div className="flex items-center justify-between gap-2 mb-1">
                  <span className="text-xs font-medium truncate">{preset.label}</span>
                  <span className="inline-flex items-center gap-1 shrink-0">
                    {preset.swatch.map((color, idx) => (
                      <span
                        key={idx}
                        className="w-2.5 h-2.5 rounded-full border border-white/15"
                        style={{ backgroundColor: color }}
                      />
                    ))}
                  </span>
                </div>
                <p className="text-[11px] text-[var(--text-muted)] line-clamp-2">
                  {preset.description}
                </p>
              </button>
            );
          })}
        </div>
      </div>

      <div className="flex items-center justify-between p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">
        <div className="pr-4">
          <p className="text-sm font-medium text-[var(--text-primary)]">{t('settings.appearance.ambient')}</p>
          <p className="text-xs text-[var(--text-muted)]">
            {t('settings.appearance.ambientDesc')}
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-label={t('settings.appearance.ambient')}
          aria-checked={draft.ambientBackdrop ?? true}
          onClick={() =>
            setDraft({ ...draft, ambientBackdrop: !(draft.ambientBackdrop ?? true) })
          }
          className={`w-10 h-5 rounded-full transition-colors p-0.5 shrink-0 ${
            (draft.ambientBackdrop ?? true)
              ? 'bg-[var(--accent-coral-fill)]'
              : 'bg-[var(--bg-elevated)]'
          }`}
        >
          <span
            className={`block w-4 h-4 rounded-full bg-white transition-transform ${
              (draft.ambientBackdrop ?? true) ? 'translate-x-5' : 'translate-x-0'
            }`}
          />
        </button>
      </div>

      <div className="flex items-center justify-between p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">
        <div className="pr-4">
          <p className="text-sm font-medium text-[var(--text-primary)]">{t('settings.appearance.adaptive')}</p>
          <p className="text-xs text-[var(--text-muted)]">
            {t('settings.appearance.adaptiveDesc')}
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-label={t('settings.appearance.adaptive')}
          aria-checked={draft.adaptiveAccent ?? false}
          onClick={() => {
            const nextAdaptive = !(draft.adaptiveAccent ?? false);
            setDraft({
              ...draft,
              adaptiveAccent: nextAdaptive,
              themePreset: nextAdaptive ? 'adaptive-tonal' : 'nocturne-rose',
            });
          }}
          className={`w-10 h-5 rounded-full transition-colors p-0.5 shrink-0 ${
            draft.adaptiveAccent
              ? 'bg-[var(--accent-coral-fill)]'
              : 'bg-[var(--bg-elevated)]'
          }`}
        >
          <span
            className={`block w-4 h-4 rounded-full bg-white transition-transform ${
              draft.adaptiveAccent ? 'translate-x-5' : 'translate-x-0'
            }`}
          />
        </button>
      </div>

      <div className="flex items-center justify-between p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">
        <div className="pr-4">
          <p className="text-sm font-medium text-[var(--text-primary)]">{t('settings.appearance.dynamicGlass')}</p>
          <p className="text-xs text-[var(--text-muted)]">
            {t('settings.appearance.dynamicGlassDesc')}
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-label={t('settings.appearance.dynamicGlass')}
          aria-checked={draft.dynamicGlass ?? true}
          onClick={() =>
            setDraft({ ...draft, dynamicGlass: !(draft.dynamicGlass ?? true) })
          }
          className={`w-10 h-5 rounded-full transition-colors p-0.5 shrink-0 ${
            (draft.dynamicGlass ?? true)
              ? 'bg-[var(--accent-coral-fill)]'
              : 'bg-[var(--bg-elevated)]'
          }`}
        >
          <span
            className={`block w-4 h-4 rounded-full bg-white transition-transform ${
              (draft.dynamicGlass ?? true) ? 'translate-x-5' : 'translate-x-0'
            }`}
          />
        </button>
      </div>

      <div className="flex items-center justify-between p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">
        <div className="pr-4">
          <p className="text-sm font-medium text-[var(--text-primary)]">{t('settings.appearance.density')}</p>
          <p className="text-xs text-[var(--text-muted)]">
            {t('settings.appearance.densityDesc')}
          </p>
        </div>
        <div className="inline-flex rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-0.5">
          {(['comfortable', 'compact'] as const).map((mode) => (
            <button
              key={mode}
              type="button"
              onClick={() => setDraft({ ...draft, layoutDensity: mode })}
              className={`tactile-press px-2.5 py-1 rounded-md text-xs font-medium capitalize transition-colors ${
                (draft.layoutDensity ?? 'comfortable') === mode
                  ? 'bg-[var(--bg-active-row)] text-[var(--text-primary)]'
                  : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
              }`}
            >
              {mode}
            </button>
          ))}
        </div>
      </div>

      <div className="flex items-center justify-between p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">
        <div className="pr-4">
          <p className="text-sm font-medium text-[var(--text-primary)]">{t('settings.language')}</p>
          <p className="text-xs text-[var(--text-muted)]">{t('settings.language.desc')}</p>
        </div>
        <div className="inline-flex rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-0.5">
          {(
            [
              { id: 'en', label: 'English' },
              { id: 'id', label: 'Indonesia' },
            ] as const
          ).map((opt) => (
            <button
              key={opt.id}
              type="button"
              onClick={() => {
                setLanguage(opt.id);
                setDraft({ ...draft, language: opt.id });
              }}
              className={`tactile-press px-2.5 py-1 rounded-md text-xs font-medium transition-colors ${
                language === opt.id
                  ? 'bg-[var(--bg-active-row)] text-[var(--text-primary)]'
                  : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
              }`}
            >
              {opt.label}
            </button>
          ))}
        </div>
      </div>
    </>
  );
};
