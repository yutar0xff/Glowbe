import { useState } from 'react'
import { Link } from 'react-router-dom'
import { Code2, Cpu, Globe, Monitor, Moon, Network, Sun } from 'lucide-react'
import { Button } from '@/components/ui/button'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { useI18n } from '@/i18n'
import { cn } from '@/lib/utils'
import { patchDevice } from '@/v2/client'
import { CompactSlider } from '@/v2/components/CompactSlider'
import { useTheme } from '@/v2/theme'
import type { DeviceListEntry } from '@/v2/types'

export function SettingsView({
  devices,
  activeDevice,
  onSelectDevice,
  onDeviceUpdated,
  onError,
}: {
  devices: DeviceListEntry[]
  activeDevice: DeviceListEntry | null
  onSelectDevice: (id: string) => void
  onDeviceUpdated: () => void
  onError: (msg: string | null) => void
}) {
  const { t, locale, setLocale } = useI18n()
  const { theme, setTheme } = useTheme()
  const [ledGammaDraft, setLedGammaDraft] = useState<number | null>(null)
  const ledGamma = ledGammaDraft ?? activeDevice?.ledGamma ?? 1.0

  const commitGamma = async (next: number) => {
    if (!activeDevice) return
    onError(null)
    try {
      await patchDevice(activeDevice.id, { ledGamma: next })
      setLedGammaDraft(null)
      onDeviceUpdated()
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e))
    }
  }

  return (
    <div className="space-y-5">
      {/* Device Card */}
      <section className="space-y-3 rounded-xl border border-border bg-card p-3.5 shadow-sm">
        <div className="flex items-center gap-1.5 text-xs font-semibold">
          <Cpu className="h-3.5 w-3.5 text-cyan-400" />
          <span>{t('settings.deviceTitle')}</span>
        </div>

        <Select value={activeDevice?.id ?? ''} onValueChange={onSelectDevice}>
          <SelectTrigger className="h-9 text-xs">
            <SelectValue placeholder="Select device" />
          </SelectTrigger>
          <SelectContent>
            {devices.map((d) => (
              <SelectItem key={d.id} value={d.id}>
                {d.displayName} ({d.kind === 'esp32' ? d.espIp ?? 'Wi-Fi' : 'Virtual'})
              </SelectItem>
            ))}
          </SelectContent>
        </Select>

        {activeDevice && (
          <div className="grid grid-cols-2 gap-2 rounded-lg bg-muted/40 p-2.5 font-mono text-[11px] sm:grid-cols-4">
            <div>
              <span className="block text-[10px] text-muted-foreground">LEDs</span>
              <span>{activeDevice.ledCount}</span>
            </div>
            <div>
              <span className="block text-[10px] text-muted-foreground">FPS</span>
              <span>
                {activeDevice.telemetry.fpsOut.toFixed(0)} / {activeDevice.outputFps}
              </span>
            </div>
            <div>
              <span className="block text-[10px] text-muted-foreground">Format</span>
              <span className="uppercase">{activeDevice.pixelFormat}</span>
            </div>
            <div>
              <span className="block text-[10px] text-muted-foreground">Layout</span>
              <span className="truncate">{activeDevice.layoutId}</span>
            </div>
          </div>
        )}
      </section>

      {/* Appearance & Language */}
      <section className="space-y-3.5 rounded-xl border border-border bg-card p-3.5 shadow-sm">
        <h3 className="text-xs font-semibold tracking-wider text-muted-foreground uppercase">
          {t('settings.appearanceTitle')}
        </h3>

        <div className="space-y-2">
          <span className="text-xs font-medium text-muted-foreground">{t('settings.theme')}</span>
          <div className="grid grid-cols-3 gap-2">
            {(
              [
                { id: 'dark', label: t('settings.themeDark'), icon: <Moon className="h-3.5 w-3.5" /> },
                { id: 'light', label: t('settings.themeLight'), icon: <Sun className="h-3.5 w-3.5" /> },
                { id: 'system', label: t('settings.themeSystem'), icon: <Monitor className="h-3.5 w-3.5" /> },
              ] as const
            ).map((opt) => (
              <button
                key={opt.id}
                type="button"
                onClick={() => setTheme(opt.id)}
                className={cn(
                  'flex min-w-0 items-center justify-center gap-1.5 rounded-lg border px-2 py-2 text-xs font-medium transition',
                  theme === opt.id
                    ? 'border-primary bg-primary text-primary-foreground'
                    : 'border-border bg-background/60 hover:bg-accent/50',
                )}
              >
                {opt.icon}
                <span className="truncate">{opt.label}</span>
              </button>
            ))}
          </div>
        </div>

        <div className="space-y-2">
          <span className="flex items-center gap-1.5 text-xs font-medium text-muted-foreground">
            <Globe className="h-3.5 w-3.5" />
            <span>{t('settings.language')}</span>
          </span>
          <div className="grid grid-cols-2 gap-2">
            {(
              [
                { id: 'ja', label: '日本語' },
                { id: 'en', label: 'English' },
              ] as const
            ).map((lang) => (
              <button
                key={lang.id}
                type="button"
                onClick={() => setLocale(lang.id)}
                className={cn(
                  'rounded-lg border px-3 py-2 text-xs font-medium transition',
                  locale === lang.id
                    ? 'border-primary bg-primary text-primary-foreground'
                    : 'border-border bg-background/60 hover:bg-accent/50',
                )}
              >
                {lang.label}
              </button>
            ))}
          </div>
        </div>
      </section>

      {/* Quick LED Gamma / Contrast */}
      <section className="space-y-3 rounded-xl border border-border bg-card p-3.5 shadow-sm">
        <h3 className="text-xs font-semibold tracking-wider text-muted-foreground uppercase">
          {t('settings.colorQuick')}
        </h3>

        <CompactSlider
          label={t('settings.ledGamma')}
          value={ledGamma}
          min={0.7}
          max={2.0}
          step={0.05}
          decimals={2}
          disabled={!activeDevice}
          onChange={setLedGammaDraft}
          onCommit={(v) => void commitGamma(v)}
        />

        <div className="grid grid-cols-3 gap-2">
          {[
            { label: 'Natural 1.0', val: 1.0 },
            { label: 'Warm 1.2', val: 1.2 },
            { label: 'Contrast 1.45', val: 1.45 },
          ].map((preset) => (
            <Button
              key={preset.label}
              type="button"
              size="sm"
              variant={Math.abs(ledGamma - preset.val) < 0.03 ? 'default' : 'outline'}
              disabled={!activeDevice}
              onClick={() => {
                setLedGammaDraft(preset.val)
                void commitGamma(preset.val)
              }}
              className="h-8 text-xs"
            >
              {preset.label}
            </Button>
          ))}
        </div>
      </section>

      {/* Developer & Chain Profiles Links */}
      <section className="space-y-3 rounded-xl border border-border bg-card p-3.5 shadow-sm">
        <h3 className="text-xs font-semibold tracking-wider text-muted-foreground uppercase">
          {t('settings.devTitle')}
        </h3>
        <p className="text-xs text-muted-foreground">{t('settings.devDesc')}</p>
        <div className="flex flex-wrap gap-2">
          <Link
            to="/dev"
            className="inline-flex h-9 flex-1 items-center justify-center gap-1.5 rounded-lg bg-primary px-3 text-xs font-semibold text-primary-foreground transition hover:opacity-90"
          >
            <Code2 className="h-3.5 w-3.5" />
            <span>{t('settings.openDev')}</span>
          </Link>
          <Link
            to="/dev/chain-profiles"
            className="inline-flex h-9 flex-1 items-center justify-center gap-1.5 rounded-lg border border-border bg-secondary px-3 text-xs font-semibold text-secondary-foreground transition hover:bg-secondary/80"
          >
            <Network className="h-3.5 w-3.5" />
            <span>{t('settings.openChain')}</span>
          </Link>
        </div>
      </section>
    </div>
  )
}
