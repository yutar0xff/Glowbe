import type { ReactNode } from 'react'
import { Link } from 'react-router-dom'
import { Code2, Globe, Moon, RefreshCw, Sparkles, Sun, Wifi, WifiOff } from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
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
import { useTheme } from '@/v2/theme'
import type { DeviceListEntry, TelemetrySnapshot } from '@/v2/types'

export type ShellTabItem<K extends string = string> = {
  id: K
  label: string
  icon: ReactNode
}

export function StudioShell<K extends string>({
  mode,
  devices,
  activeDevice,
  onSelectDevice,
  wsStatus,
  previewFps,
  telemetry,
  error,
  onRefresh,
  tabs,
  activeTab,
  onTabChange,
  stage,
  children,
}: {
  mode: 'everyday' | 'dev'
  devices: DeviceListEntry[]
  activeDevice: DeviceListEntry | null
  onSelectDevice: (id: string) => void
  wsStatus: 'connecting' | 'connected' | 'disconnected'
  previewFps: number
  telemetry: TelemetrySnapshot | null
  error: string | null
  onRefresh: () => void
  tabs: ShellTabItem<K>[]
  activeTab: K
  onTabChange: (tab: K) => void
  stage: ReactNode
  children: ReactNode
}) {
  const { t, locale, toggleLocale } = useI18n()
  const { resolved, setTheme } = useTheme()
  const effectiveTelemetry = telemetry ?? activeDevice?.telemetry

  return (
    <div className="fixed inset-0 flex flex-col overflow-hidden bg-background text-foreground">
      {/* Slim Top Workstation Bar (48px) */}
      <header className="flex h-12 min-w-0 shrink-0 items-center justify-between gap-2 overflow-hidden border-b border-border bg-card/85 px-3 backdrop-blur-md">
        <div className="flex min-w-0 items-center gap-2">
          <Link to="/" className="flex min-w-0 shrink-0 items-center gap-2 text-sm font-semibold tracking-tight">
            <span className="h-2.5 w-2.5 shrink-0 rounded-full bg-cyan-400 shadow-[0_0_10px_#22d3ee]" />
            <span className="truncate text-xs sm:text-sm">{t('app.title')}</span>
            {mode === 'dev' && (
              <span className="rounded bg-primary/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-primary">
                PRO
              </span>
            )}
          </Link>

          {devices.length > 0 && (
            <Select value={activeDevice?.id ?? ''} onValueChange={onSelectDevice}>
              <SelectTrigger
                aria-label="Select device"
                className="h-8 w-[145px] truncate text-xs sm:w-[190px]"
              >
                <SelectValue placeholder="Device" />
              </SelectTrigger>
              <SelectContent>
                {devices.map((d) => (
                  <SelectItem key={d.id} value={d.id}>
                    <span className="truncate">{d.displayName}</span>
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}

          {/* Compact telemetry status badge */}
          <div className="hidden items-center gap-1.5 rounded-full border border-border bg-muted/40 px-2.5 py-1 text-[11px] font-medium md:flex">
            {wsStatus === 'connected' ? (
              <Wifi className="h-3 w-3 text-emerald-400" />
            ) : (
              <WifiOff className="h-3 w-3 text-amber-400" />
            )}
            <span className="tabular-nums">
              {wsStatus === 'connected'
                ? `${t('status.live')} ${previewFps}fps`
                : wsStatus === 'connecting'
                  ? t('status.connecting')
                  : t('status.offline')}
            </span>
            {effectiveTelemetry && effectiveTelemetry.fpsOut > 0 && (
              <span className="text-muted-foreground tabular-nums">
                · TX {effectiveTelemetry.fpsOut.toFixed(0)}
              </span>
            )}
            {effectiveTelemetry?.espRssi !== undefined && (
              <span className="hidden text-muted-foreground tabular-nums xl:inline">
                · {effectiveTelemetry.espRssi}dBm
              </span>
            )}
          </div>
        </div>

        {/* Right utility actions */}
        <div className="flex shrink-0 items-center gap-1">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={toggleLocale}
            className="h-8 gap-1 px-2 text-xs font-medium"
            title={locale === 'ja' ? 'Switch to English' : '日本語に切替'}
          >
            <Globe className="h-3.5 w-3.5" />
            <span className="uppercase">{locale}</span>
          </Button>

          <Button
            type="button"
            variant="ghost"
            size="icon"
            onClick={() => setTheme(resolved === 'dark' ? 'light' : 'dark')}
            className="h-8 w-8"
            aria-label="Toggle color theme"
          >
            {resolved === 'dark' ? (
              <Sun className="h-3.5 w-3.5" />
            ) : (
              <Moon className="h-3.5 w-3.5" />
            )}
          </Button>

          <Button
            type="button"
            variant="ghost"
            size="icon"
            onClick={onRefresh}
            className="h-8 w-8"
            aria-label="Refresh"
          >
            <RefreshCw className="h-3.5 w-3.5" />
          </Button>

          {mode === 'everyday' ? (
            <Link
              to="/dev"
              className="inline-flex h-8 items-center gap-1 rounded-md border border-border bg-secondary/70 px-2.5 text-xs font-medium text-secondary-foreground transition hover:bg-secondary"
            >
              <Code2 className="h-3.5 w-3.5" />
              <span className="hidden sm:inline">{t('app.mode.dev')}</span>
              <span className="sm:hidden">Pro</span>
            </Link>
          ) : (
            <Link
              to="/"
              className="inline-flex h-8 items-center gap-1 rounded-md border border-primary/30 bg-primary/15 px-2.5 text-xs font-medium text-primary transition hover:bg-primary/25"
            >
              <Sparkles className="h-3.5 w-3.5" />
              <span>{t('dev.backStudio')}</span>
            </Link>
          )}
        </div>
      </header>

      {/* Main Split Workstation Body */}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden lg:flex-row">
        {/* Left/Top: 3D Sphere Stage */}
        <div className="min-w-0 shrink-0 overflow-hidden border-b border-border lg:min-h-0 lg:flex-1 lg:border-r lg:border-b-0">
          {stage}
        </div>

        {/* Right/Bottom: Inspector Pane */}
        <section className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-background lg:w-[440px] lg:flex-none xl:w-[540px]">
          {/* Desktop Top Inspector Tabs */}
          <nav className="hidden shrink-0 items-center gap-1 border-b border-border bg-card/50 px-3 py-2 lg:flex">
            {tabs.map((tab) => {
              const active = tab.id === activeTab
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => onTabChange(tab.id)}
                  className={cn(
                    'flex min-w-0 flex-1 items-center justify-center gap-1.5 rounded-lg px-2.5 py-1.5 text-xs font-medium transition',
                    active
                      ? 'bg-primary text-primary-foreground shadow-sm'
                      : 'text-muted-foreground hover:bg-muted/70 hover:text-foreground',
                  )}
                >
                  {tab.icon}
                  <span className="truncate">{tab.label}</span>
                </button>
              )
            })}
          </nav>

          {/* Scrollable Content Region */}
          <div className="min-h-0 min-w-0 flex-1 overflow-x-hidden overflow-y-auto px-3 py-3 sm:px-4 sm:py-4">
            {error && (
              <Alert variant="destructive" className="mb-3">
                <AlertDescription className="text-xs break-words">{error}</AlertDescription>
              </Alert>
            )}
            <div className="mx-auto w-full max-w-2xl pb-6">{children}</div>
          </div>
        </section>
      </div>

      {/* Mobile & Tablet Fixed Bottom Tab Bar */}
      <nav
        className="flex shrink-0 items-stretch justify-around border-t border-border bg-card/95 backdrop-blur-md lg:hidden"
        style={{ paddingBottom: 'env(safe-area-inset-bottom)' }}
      >
        {tabs.map((tab) => {
          const active = tab.id === activeTab
          return (
            <button
              key={tab.id}
              type="button"
              onClick={() => onTabChange(tab.id)}
              className={cn(
                'flex min-w-0 flex-1 flex-col items-center justify-center gap-0.5 py-2 text-[11px] font-medium transition',
                active ? 'text-primary' : 'text-muted-foreground hover:text-foreground',
              )}
            >
              {tab.icon}
              <span className="max-w-full truncate px-1">{tab.label}</span>
            </button>
          )
        })}
      </nav>
    </div>
  )
}
