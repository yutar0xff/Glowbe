import { useCallback, useEffect, useMemo, useState } from 'react'
import { Link, useSearchParams } from 'react-router-dom'
import { Code2, Cpu, Layers, Network, PenTool } from 'lucide-react'
import {
  readInitialActiveDeviceId,
  readRememberedDeviceId,
  writeActiveDeviceToUrl,
  writeRememberedDeviceId,
} from '@/api'
import type { TapUvHighlight } from '@/components/LayoutUvSphereCanvas'
import { useI18n } from '@/i18n'
import { cn } from '@/lib/utils'
import {
  clearLayers,
  fetchCatalog,
  fetchDevices,
  runCue,
  setAgentState,
  setBrightness,
  setIdentify,
  stopMediaPlayback,
  triggerFx,
  useGlowbeV2,
} from '@/v2/client'
import { SphereStage } from '@/v2/components/SphereStage'
import { StudioShell, type ShellTabItem } from '@/v2/components/StudioShell'
import { CanvasLabPanel } from '@/v2/panels/CanvasLabPanel'
import { DevicesPanel } from '@/v2/panels/DevicesPanel'
import { LayersPanel } from '@/v2/panels/LayersPanel'
import { ShaderLabPanel } from '@/v2/panels/ShaderLabPanel'
import type { CatalogResponse, DeviceListResponse } from '@/v2/types'

type DevTab = 'layers' | 'shader' | 'canvas' | 'devices'

export function DeveloperPage() {
  const { t } = useI18n()
  const [searchParams, setSearchParams] = useSearchParams()
  const rawTab = searchParams.get('tab')
  const activeTab: DevTab =
    rawTab === 'shader' || rawTab === 'canvas' || rawTab === 'devices' ? rawTab : 'layers'

  const setActiveTab = (tab: DevTab) => {
    const next = new URLSearchParams(searchParams)
    if (tab === 'layers') next.delete('tab')
    else next.set('tab', tab)
    setSearchParams(next, { replace: true })
  }

  const [devicesPayload, setDevicesPayload] = useState<DeviceListResponse | null>(null)
  const [catalog, setCatalog] = useState<CatalogResponse | null>(null)
  const [activeDeviceId, setActiveDeviceId] = useState<string | null>(() => readInitialActiveDeviceId())
  const [actionErr, setActionErr] = useState<string | null>(null)
  const [tapMode, setTapMode] = useState<'fx' | 'look'>('fx')
  const [identifying, setIdentifying] = useState(false)
  const [pulseHighlights, setPulseHighlights] = useState<TapUvHighlight[]>([])
  const [brightnessDraft, setBrightnessDraft] = useState<number | null>(null)
  const [mobileCollapsed, setMobileCollapsed] = useState(false)

  const reloadBootstrap = useCallback(async () => {
    try {
      const [devs, cat] = await Promise.all([fetchDevices(), fetchCatalog()])
      setDevicesPayload(devs)
      setCatalog(cat)
      setActiveDeviceId((prev) => {
        const candidate = prev ?? readRememberedDeviceId()
        const exists = candidate && devs.devices.some((d) => d.id === candidate)
        const resolved = exists ? candidate : devs.defaultDeviceId || devs.devices[0]?.id || null
        if (resolved !== prev) writeActiveDeviceToUrl(resolved)
        writeRememberedDeviceId(resolved)
        return resolved
      })
      setActionErr(null)
    } catch (e) {
      setActionErr(e instanceof Error ? e.message : String(e))
    }
  }, [])

  useEffect(() => {
    void reloadBootstrap()
  }, [reloadBootstrap])

  const activeDevice = useMemo(() => {
    if (!devicesPayload) return null
    return devicesPayload.devices.find((d) => d.id === activeDeviceId) ?? devicesPayload.devices[0] ?? null
  }, [devicesPayload, activeDeviceId])

  const brightnessPct =
    brightnessDraft ?? Math.round((activeDevice?.masterBrightness ?? 1) * 100)

  const { wsStatus, previewFps, telemetry, scene, uv, error, liveRgb, refreshScene } =
    useGlowbeV2(activeDevice?.id ?? null)

  const handleSelectDevice = useCallback((id: string) => {
    setBrightnessDraft(null)
    setActiveDeviceId(id)
    writeActiveDeviceToUrl(id)
  }, [])

  const handleSphereTap = useCallback(
    (u: number, v: number, uSphere?: number) => {
      if (!activeDevice) return
      const now = Date.now()
      const hid = `tap-${now}-${Math.random().toString(36).slice(2, 6)}`
      setPulseHighlights((prev) => [...prev.slice(-6), { id: hid, u, v, t0: now, uSphere }])
      window.setTimeout(() => {
        setPulseHighlights((prev) => prev.filter((item) => item.id !== hid))
      }, 1000)

      const rawYaw = (0.5 - u) * 360
      const yawDeg = ((((rawYaw + 180) % 360) + 360) % 360) - 180
      const pitchDeg = (0.5 - v) * 180

      if (tapMode === 'look') {
        void runCue(activeDevice.id, {
          id: 'studio.look',
          steps: [
            {
              atMs: 0,
              cmd: 'setAvatar',
              layerId: 'agent.base',
              lookYawDeg: Math.max(-75, Math.min(75, yawDeg)),
              lookPitchDeg: Math.max(-45, Math.min(45, pitchDeg - 26)),
            },
          ],
        }).catch((e) => setActionErr(e instanceof Error ? e.message : String(e)))
      } else {
        void triggerFx(activeDevice.id, {
          kind: 'ring',
          yawDeg,
          pitchDeg,
          color: '#22d3ee',
          amplitude: 1.3,
          speed: 2.2,
          durationMs: 1200,
        }).catch((e) => setActionErr(e instanceof Error ? e.message : String(e)))
      }
    },
    [activeDevice, tapMode],
  )

  const tabs: ShellTabItem<DevTab>[] = [
    { id: 'layers', label: t('dev.layers'), icon: <Layers className="h-4 w-4 shrink-0" /> },
    { id: 'shader', label: t('dev.shader'), icon: <Code2 className="h-4 w-4 shrink-0" /> },
    { id: 'canvas', label: t('dev.canvas'), icon: <PenTool className="h-4 w-4 shrink-0" /> },
    { id: 'devices', label: t('dev.devices'), icon: <Cpu className="h-4 w-4 shrink-0" /> },
  ]

  const stage = (
    <SphereStage
      uv={uv}
      liveRgb={liveRgb}
      disabled={!activeDevice}
      tapMode={tapMode}
      onTapModeChange={setTapMode}
      onSphereTap={handleSphereTap}
      pulseHighlights={pulseHighlights}
      brightnessPct={brightnessPct}
      onBrightnessChange={setBrightnessDraft}
      onBrightnessCommit={(v) => {
        if (!activeDevice) return
        void setBrightness(activeDevice.id, v / 100)
          .then(() => {
            setBrightnessDraft(null)
            return reloadBootstrap()
          })
          .catch((e) => setActionErr(e instanceof Error ? e.message : String(e)))
      }}
      onSleep={() => {
        if (!activeDevice) return
        void stopMediaPlayback(activeDevice.id)
          .catch(() => undefined)
          .then(() => setAgentState(activeDevice.id, { state: 'sleeping' }))
          .then(() => refreshScene())
          .catch((e) => setActionErr(e instanceof Error ? e.message : String(e)))
      }}
      onClear={() => {
        if (!activeDevice) return
        void Promise.allSettled([
          clearLayers(activeDevice.id),
          stopMediaPlayback(activeDevice.id),
        ]).then(() => refreshScene())
      }}
      identifying={identifying}
      onToggleIdentify={() => {
        if (!activeDevice) return
        const next = !identifying
        setIdentifying(next)
        void setIdentify(activeDevice.id, next).catch((e) =>
          setActionErr(e instanceof Error ? e.message : String(e)),
        )
      }}
      mobileCollapsible
      collapsed={mobileCollapsed}
      onToggleCollapse={() => setMobileCollapsed((c) => !c)}
      className={cn(mobileCollapsed ? 'lg:h-full' : 'h-[35dvh] min-h-[245px] lg:h-full')}
    />
  )

  return (
    <StudioShell
      mode="dev"
      devices={devicesPayload?.devices ?? []}
      activeDevice={activeDevice}
      onSelectDevice={handleSelectDevice}
      wsStatus={wsStatus}
      previewFps={previewFps}
      telemetry={telemetry}
      error={actionErr ?? error}
      onRefresh={() => {
        void reloadBootstrap()
        void refreshScene()
      }}
      tabs={tabs}
      activeTab={activeTab}
      onTabChange={setActiveTab}
      stage={stage}
    >
      {/* Quick shortcut bar inside Developer Workbench */}
      <div className="mb-4 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-border bg-card/60 px-3 py-2">
        <span className="text-xs font-medium text-muted-foreground">
          {t('dev.chainProfiles')}
        </span>
        <Link
          to="/dev/chain-profiles"
          className="inline-flex h-7 items-center gap-1.5 rounded-md border border-border bg-secondary px-2.5 text-xs font-medium text-secondary-foreground transition hover:bg-secondary/80"
        >
          <Network className="h-3.5 w-3.5" />
          <span>{t('settings.openChain')}</span>
        </Link>
      </div>

      {activeDevice && catalog && (
        <>
          {activeTab === 'layers' && (
            <LayersPanel
              deviceId={activeDevice.id}
              layers={scene?.layers ?? []}
              catalog={catalog}
              onActionDone={() => void refreshScene()}
              onError={setActionErr}
            />
          )}
          {activeTab === 'shader' && (
            <ShaderLabPanel
              deviceId={activeDevice.id}
              catalog={catalog}
              onActionDone={() => void refreshScene()}
            />
          )}
          {activeTab === 'canvas' && (
            <CanvasLabPanel
              deviceId={activeDevice.id}
              catalog={catalog}
              onActionDone={() => void refreshScene()}
              onError={setActionErr}
            />
          )}
          {activeTab === 'devices' && devicesPayload && (
            <DevicesPanel
              devices={devicesPayload.devices}
              discovered={devicesPayload.discovered}
              activeDeviceId={activeDevice.id}
              onSelectDevice={handleSelectDevice}
              onDevicesChanged={() => {
                void reloadBootstrap()
                void refreshScene()
              }}
              onError={setActionErr}
            />
          )}
        </>
      )}
    </StudioShell>
  )
}
