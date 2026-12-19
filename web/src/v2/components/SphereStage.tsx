import { ChevronDown, ChevronUp, Eye, Lightbulb, Moon, Sparkles, Trash2 } from 'lucide-react'
import { LayoutUvSphereCanvas, type TapUvHighlight } from '@/components/LayoutUvSphereCanvas'
import { Button } from '@/components/ui/button'
import { Slider } from '@/components/ui/slider'
import { useI18n } from '@/i18n'
import { cn } from '@/lib/utils'
import type { LayoutUvResponse } from '@/types'

export function SphereStage({
  uv,
  liveRgb,
  disabled,
  tapMode,
  onTapModeChange,
  onSphereTap,
  pulseHighlights,
  brightnessPct,
  onBrightnessChange,
  onBrightnessCommit,
  onSleep,
  onClear,
  identifying,
  onToggleIdentify,
  collapsed,
  onToggleCollapse,
  mobileCollapsible,
  className,
}: {
  uv: LayoutUvResponse | null
  liveRgb: Uint8Array | null
  disabled: boolean
  tapMode: 'fx' | 'look'
  onTapModeChange: (mode: 'fx' | 'look') => void
  onSphereTap: (u: number, v: number, uSphere?: number) => void
  pulseHighlights: TapUvHighlight[]
  brightnessPct: number
  onBrightnessChange: (pct: number) => void
  onBrightnessCommit: (pct: number) => void
  onSleep: () => void
  onClear: () => void
  identifying: boolean
  onToggleIdentify: () => void
  collapsed?: boolean
  onToggleCollapse?: () => void
  mobileCollapsible?: boolean
  className?: string
}) {
  const { t } = useI18n()

  if (mobileCollapsible && collapsed) {
    return (
      <div
        className={cn(
          'flex items-center justify-between gap-2 border-b border-border bg-[#05070b] px-3 py-2 text-white',
          className,
        )}
      >
        <div className="flex items-center gap-2">
          <span className="h-2.5 w-2.5 rounded-full bg-cyan-400 shadow-[0_0_8px_#22d3ee]" />
          <span className="text-xs font-medium text-white/85">{t('stage.showSphere')}</span>
        </div>
        <div className="flex items-center gap-1.5">
          <Button
            type="button"
            size="sm"
            variant="ghost"
            className="h-7 gap-1 px-2 text-xs text-white/80 hover:bg-white/10 hover:text-white"
            onClick={onSleep}
            disabled={disabled}
          >
            <Moon className="h-3.5 w-3.5" />
            <span>{t('stage.sleep')}</span>
          </Button>
          <Button
            type="button"
            size="sm"
            variant="secondary"
            className="h-7 gap-1 bg-white/10 px-2.5 text-xs text-white hover:bg-white/20"
            onClick={onToggleCollapse}
          >
            <ChevronDown className="h-3.5 w-3.5" />
          </Button>
        </div>
      </div>
    )
  }

  return (
    <div
      className={cn(
        'relative flex min-w-0 flex-col overflow-hidden bg-[#05070b] text-white',
        className,
      )}
    >
      <div className="relative min-h-0 min-w-0 flex-1 overflow-hidden">
        <LayoutUvSphereCanvas
          uv={uv}
          disabled={disabled}
          onSphereTap={onSphereTap}
          pulseHighlights={pulseHighlights}
          liveLedRgb={liveRgb}
          fillContainer
          hideDistanceBar
          hint={tapMode === 'look' ? t('stage.hintLook') : t('stage.hintFx')}
        />

        {mobileCollapsible && onToggleCollapse && (
          <button
            type="button"
            onClick={onToggleCollapse}
            aria-label={t('stage.hideSphere')}
            className="absolute top-2.5 right-2.5 z-10 flex h-7 items-center gap-1 rounded-full border border-white/15 bg-black/60 px-2.5 text-[11px] font-medium text-white/80 backdrop-blur-md transition hover:bg-black/80"
          >
            <ChevronUp className="h-3.5 w-3.5" />
            <span className="hidden sm:inline">{t('stage.hideSphere')}</span>
          </button>
        )}
      </div>

      {/* Bottom stage control bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-white/10 bg-[#080b11]/95 px-3 py-2 backdrop-blur-md">
        {/* Tap mode segmented pill */}
        <div className="inline-flex rounded-lg border border-white/12 bg-white/5 p-0.5">
          <button
            type="button"
            disabled={disabled}
            onClick={() => onTapModeChange('fx')}
            className={cn(
              'flex items-center gap-1 rounded-md px-2.5 py-1 text-[11px] font-medium transition',
              tapMode === 'fx'
                ? 'bg-cyan-500 text-slate-950 shadow-sm'
                : 'text-white/70 hover:text-white',
            )}
          >
            <Sparkles className="h-3 w-3" />
            <span>{t('stage.tapFx')}</span>
          </button>
          <button
            type="button"
            disabled={disabled}
            onClick={() => onTapModeChange('look')}
            className={cn(
              'flex items-center gap-1 rounded-md px-2.5 py-1 text-[11px] font-medium transition',
              tapMode === 'look'
                ? 'bg-cyan-500 text-slate-950 shadow-sm'
                : 'text-white/70 hover:text-white',
            )}
          >
            <Eye className="h-3 w-3" />
            <span>{t('stage.tapLook')}</span>
          </button>
        </div>

        {/* Brightness inline control */}
        <div className="flex min-w-[130px] flex-1 max-w-[220px] items-center gap-2 px-1">
          <span className="shrink-0 text-[11px] font-medium text-white/65">
            {t('stage.brightness')}
          </span>
          <Slider
            min={5}
            max={100}
            step={1}
            value={[brightnessPct]}
            disabled={disabled}
            onValueChange={(vals) => {
              const v = vals[0]
              if (v !== undefined) onBrightnessChange(v)
            }}
            onValueCommit={(vals) => {
              const v = vals[0]
              if (v !== undefined) onBrightnessCommit(v)
            }}
            aria-label={t('stage.brightness')}
          />
          <span className="w-8 shrink-0 text-right font-mono text-[11px] tabular-nums text-white/85">
            {brightnessPct}%
          </span>
        </div>

        {/* Quick actions */}
        <div className="flex items-center gap-1">
          <Button
            type="button"
            size="sm"
            variant="ghost"
            disabled={disabled}
            onClick={onSleep}
            className="h-7 gap-1 px-2 text-[11px] text-white/80 hover:bg-white/10 hover:text-white"
          >
            <Moon className="h-3 w-3" />
            <span>{t('stage.sleep')}</span>
          </Button>
          <Button
            type="button"
            size="sm"
            variant="ghost"
            disabled={disabled}
            onClick={onClear}
            className="h-7 gap-1 px-2 text-[11px] text-white/80 hover:bg-white/10 hover:text-white"
          >
            <Trash2 className="h-3 w-3" />
            <span>{t('stage.clear')}</span>
          </Button>
          <Button
            type="button"
            size="sm"
            variant={identifying ? 'default' : 'ghost'}
            disabled={disabled}
            onClick={onToggleIdentify}
            className={cn(
              'h-7 gap-1 px-2 text-[11px]',
              identifying
                ? 'bg-amber-400 text-slate-950 hover:bg-amber-300'
                : 'text-white/80 hover:bg-white/10 hover:text-white',
            )}
          >
            <Lightbulb className="h-3 w-3" />
            <span>{t('stage.identify')}</span>
          </Button>
        </div>
      </div>
    </div>
  )
}
