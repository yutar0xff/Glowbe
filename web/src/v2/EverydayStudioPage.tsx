import { useCallback, useEffect, useMemo, useState } from 'react'
import { useSearchParams } from 'react-router-dom'
import { Film, Palette, Settings, Smile } from 'lucide-react'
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
import type { CatalogResponse, DeviceListResponse } from '@/v2/types'
import { CompanionView } from './views/CompanionView'
import { MediaView } from './views/MediaView'
import { ScenesView } from './views/ScenesView'
import { SettingsView } from './views/SettingsView'

type EverydayTab = 'companion' | 'scenes' | 'media' | 'settings'

export function EverydayStudioPage() {
  const { t } = useI18n()
  const [searchParams, setSearchParams] = useSearchParams()
  const rawTab = searchParams.get('tab')
  const activeTab: EverydayTab =
    rawTab === 'scenes' || rawTab === 'media' || rawTab === 'settings' ? rawTab : 'companion'

  const setActiveTab = (tab: EverydayTab) => {
    const next = new URLSearchParams(searchParams)
    if (tab === 'companion') next.delete('tab')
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

  const tabs: ShellTabItem<EverydayTab>[] = [
    { id: 'companion', label: t('nav.companion'), icon: <Smile className="h-4 w-4 shrink-0" /> },
    { id: 'scenes', label: t('nav.scenes'), icon: <Palette className="h-4 w-4 shrink-0" /> },
    { id: 'media', label: t('nav.media'), icon: <Film className="h-4 w-4 shrink-0" /> },
    { id: 'settings', label: t('nav.settings'), icon: <Settings className="h-4 w-4 shrink-0" /> },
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
      mode="everyday"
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
      {activeTab === 'companion' && (
        <CompanionView
          key={activeDevice?.id ?? 'none'}
          deviceId={activeDevice?.id ?? null}
          catalog={catalog}
          scene={scene}
          onError={setActionErr}
          onSceneUpdated={() => void refreshScene()}
        />
      )}
      {activeTab === 'scenes' && (
        <ScenesView
          deviceId={activeDevice?.id ?? null}
          onError={setActionErr}
          onSceneUpdated={() => void refreshScene()}
        />
      )}
      {activeTab === 'media' && (
        <MediaView
          deviceId={activeDevice?.id ?? null}
          onError={setActionErr}
          onSceneUpdated={() => void refreshScene()}
        />
      )}
      {activeTab === 'settings' && (
        <SettingsView
          key={activeDevice?.id ?? 'none'}
          devices={devicesPayload?.devices ?? []}
          activeDevice={activeDevice}
          onSelectDevice={handleSelectDevice}
          onDeviceUpdated={() => void reloadBootstrap()}
          onError={setActionErr}
        />
      )}
    </StudioShell>
  )
}
