import { useState } from 'react'
import { Link } from 'react-router-dom'
import { Cpu, Palette, Plus, Radio, Trash2 } from 'lucide-react'
import { NumberSliderRow } from '@/components/NumberSliderRow'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Switch } from '@/components/ui/switch'
import { createDevice, deleteDevice, patchDevice } from '@/v2/client'
import type { DeviceKind, DeviceListEntry, DiscoveredV2Device } from '@/v2/types'

export function DevicesPanel({
  devices,
  discovered,
  activeDeviceId,
  onSelectDevice,
  onDevicesChanged,
  onError,
}: {
  devices: DeviceListEntry[]
  discovered: DiscoveredV2Device[]
  activeDeviceId: string | null
  onSelectDevice: (id: string) => void
  onDevicesChanged: () => void
  onError: (msg: string) => void
}) {
  const [newName, setNewName] = useState('Virtual Sphere')
  const [newKind, setNewKind] = useState<DeviceKind>('virtual')
  const [newHost, setNewHost] = useState('')
  const [newLayout, setNewLayout] = useState('geodesic-2v-60panel')
  const [busy, setBusy] = useState(false)
  const activeDevice = devices.find((d) => d.id === activeDeviceId) ?? devices[0] ?? null

  const run = async (fn: () => Promise<unknown>) => {
    setBusy(true)
    try {
      await fn()
      onDevicesChanged()
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="space-y-4">
      <Card>
        <CardHeader className="pb-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <CardTitle className="flex items-center gap-2 text-base">
                <Cpu className="size-4 text-cyan-400" aria-hidden />
                Registered Devices ({devices.length})
              </CardTitle>
              <CardDescription>
                Physical ESP32 spheres &amp; headless Virtual spheres for simulation / MCP inspection.
              </CardDescription>
            </div>
            <Button type="button" size="sm" variant="outline" asChild>
              <Link to="/chain-profiles">Chain Profiles</Link>
            </Button>
          </div>
        </CardHeader>
        <CardContent className="space-y-3">
          {devices.map((d) => {
            const isActive = d.id === activeDeviceId
            return (
              <div
                key={d.id}
                className="flex flex-col gap-3 rounded-lg border border-border bg-muted/20 p-3 sm:flex-row sm:items-center sm:justify-between"
              >
                <div className="min-w-0 space-y-1">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <button
                      type="button"
                      className="text-left text-sm font-semibold hover:text-cyan-400"
                      onClick={() => onSelectDevice(d.id)}
                    >
                      {d.displayName || d.id}
                    </button>
                    <Badge variant={d.kind === 'virtual' ? 'outline' : 'secondary'} className="font-mono text-[10px]">
                      {d.kind}
                    </Badge>
                    {isActive ? (
                      <Badge className="bg-cyan-500/20 font-mono text-[10px] text-cyan-300">
                        active
                      </Badge>
                    ) : null}
                  </div>
                  <p className="font-mono text-[11px] text-muted-foreground">
                    {d.layoutId} · {d.ledCount} LEDs · {d.outputFps} FPS
                    {d.espIp ? ` · ${d.espIp}` : d.mdnsHostname ? ` · ${d.mdnsHostname}.local` : ''}
                  </p>
                </div>

                <div className="flex flex-wrap items-center gap-3">
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    className="h-7 font-mono text-xs"
                    disabled={busy}
                    onClick={() =>
                      void run(() =>
                        patchDevice(d.id, {
                          pixelFormat: d.pixelFormat === 'rgb888' ? 'rgb565' : 'rgb888',
                        }),
                      )
                    }
                  >
                    {d.pixelFormat.toUpperCase()}
                  </Button>

                  <div className="flex items-center gap-1.5">
                    <Switch
                      id={`lowlat-${d.id}`}
                      checked={d.lowLatency}
                      disabled={busy}
                      onCheckedChange={(checked) =>
                        void run(() => patchDevice(d.id, { lowLatency: checked }))
                      }
                    />
                    <Label htmlFor={`lowlat-${d.id}`} className="text-xs">
                      LowLat
                    </Label>
                  </div>

                  {devices.length > 1 ? (
                    <Button
                      type="button"
                      size="icon-sm"
                      variant="ghost"
                      disabled={busy}
                      onClick={() => {
                        if (!window.confirm(`Delete device "${d.displayName || d.id}"?`)) return
                        void run(() => deleteDevice(d.id))
                      }}
                      aria-label={`Delete ${d.displayName || d.id}`}
                    >
                      <Trash2 className="size-3.5 text-destructive" aria-hidden />
                    </Button>
                  ) : null}
                </div>
              </div>
            )
          })}
        </CardContent>
      </Card>

      {activeDevice ? (
        <Card>
          <CardHeader className="pb-3">
            <CardTitle className="flex items-center gap-2 text-base">
              <Palette className="size-4 text-cyan-400" aria-hidden />
              LED Color Calibration — {activeDevice.displayName || activeDevice.id}
            </CardTitle>
            <CardDescription>
              Physical WS2812B LEDs are driven in perceptual Linear RGB (preview stays sRGB). Tune
              midtone contrast (<code className="font-mono">ledGamma</code>) &amp; RGB balance.
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            <div className="flex flex-wrap gap-1.5">
              <Button
                type="button"
                size="sm"
                variant="outline"
                className="h-7 text-xs"
                disabled={busy}
                onClick={() =>
                  void run(() =>
                    patchDevice(activeDevice.id, { ledGamma: 1.0, colorBalance: [1.0, 1.0, 1.0] }),
                  )
                }
              >
                Linear (1.0)
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                className="h-7 text-xs"
                disabled={busy}
                onClick={() =>
                  void run(() =>
                    patchDevice(activeDevice.id, { ledGamma: 1.1, colorBalance: [1.0, 0.88, 0.78] }),
                  )
                }
              >
                WS2812B Warm
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                className="h-7 text-xs"
                disabled={busy}
                onClick={() =>
                  void run(() =>
                    patchDevice(activeDevice.id, { ledGamma: 0.8, colorBalance: [1.0, 1.0, 1.0] }),
                  )
                }
              >
                Soft Shadow (0.8)
              </Button>
            </div>

            <NumberSliderRow
              id="v2-led-gamma"
              label="LED Gamma"
              min={0.4}
              max={2.2}
              step={0.05}
              value={activeDevice.ledGamma ?? 1.0}
              disabled={busy}
              onCommit={(val) =>
                void run(() => patchDevice(activeDevice.id, { ledGamma: val }))
              }
            />

            <div className="grid gap-3 sm:grid-cols-3">
              {(['Red', 'Green', 'Blue'] as const).map((chLabel, idx) => {
                const bal = activeDevice.colorBalance ?? [1.0, 1.0, 1.0]
                return (
                  <NumberSliderRow
                    key={chLabel}
                    id={`v2-bal-${chLabel.toLowerCase()}`}
                    label={chLabel}
                    min={0.2}
                    max={1.0}
                    step={0.02}
                    value={bal[idx] ?? 1.0}
                    disabled={busy}
                    onCommit={(val) => {
                      const next: [number, number, number] = [
                        bal[0] ?? 1.0,
                        bal[1] ?? 1.0,
                        bal[2] ?? 1.0,
                      ]
                      next[idx] = val
                      void run(() => patchDevice(activeDevice.id, { colorBalance: next }))
                    }}
                  />
                )
              })}
            </div>
          </CardContent>
        </Card>
      ) : null}

      <Card>
        <CardHeader className="pb-2">
          <CardTitle className="flex items-center gap-2 text-sm">
            <Radio className="size-4 text-cyan-400" aria-hidden />
            Wire v2 Discovery (HELLO Broadcasts)
          </CardTitle>
        </CardHeader>
        <CardContent>
          {discovered.length === 0 ? (
            <p className="text-xs text-muted-foreground">
              No Wire v2 ESP32 HELLO packets seen in the last 60s.
            </p>
          ) : (
            <div className="space-y-2">
              {discovered.map((item) => (
                <div
                  key={item.deviceUid}
                  className="flex flex-wrap items-center justify-between gap-2 rounded border border-border/70 px-3 py-2"
                >
                  <div className="font-mono text-xs">
                    <span className="font-semibold">{item.ip}</span> · UID {item.deviceUid} ·{' '}
                    {item.layoutId} ({item.ledCount} LEDs) · fw {item.fwVersion} · caps=0x
                    {item.capsMask.toString(16)}
                  </div>
                  {item.registeredDeviceId ? (
                    <Badge variant="secondary" className="font-mono text-[10px]">
                      Registered
                    </Badge>
                  ) : (
                    <Button
                      type="button"
                      size="sm"
                      variant="secondary"
                      className="h-7 text-xs"
                      disabled={busy}
                      onClick={() =>
                        void run(() =>
                          createDevice({
                            displayName: `Glowbe ${item.ip}`,
                            kind: 'esp32',
                            deviceUid: item.deviceUid,
                            espIp: item.ip,
                            layoutId: item.layoutId,
                            outputFps: item.maxFps || 120,
                            pixelFormat: 'rgb888',
                            lowLatency: true,
                          }),
                        )
                      }
                    >
                      Register
                    </Button>
                  )}
                </div>
              ))}
            </div>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader className="pb-2">
          <CardTitle className="text-sm">Add Device Manually</CardTitle>
        </CardHeader>
        <CardContent className="grid gap-3 sm:grid-cols-5">
          <Input
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            placeholder="Display name"
            className="h-8 text-xs sm:col-span-2"
          />
          <div className="flex gap-1">
            {(['virtual', 'esp32'] as const).map((k) => (
              <Button
                key={k}
                type="button"
                size="sm"
                variant={newKind === k ? 'default' : 'outline'}
                className="h-8 flex-1 font-mono text-xs"
                onClick={() => setNewKind(k)}
              >
                {k}
              </Button>
            ))}
          </div>
          <Input
            value={newKind === 'esp32' ? newHost : newLayout}
            onChange={(e) =>
              newKind === 'esp32' ? setNewHost(e.target.value) : setNewLayout(e.target.value)
            }
            placeholder={newKind === 'esp32' ? 'ESP IP or hostname' : 'layoutId'}
            className="h-8 font-mono text-xs"
          />
          <Button
            type="button"
            size="sm"
            disabled={busy}
            className="h-8 text-xs"
            onClick={() =>
              void run(() =>
                createDevice({
                  displayName: newName.trim() || 'Glowbe Sphere',
                  kind: newKind,
                  ...(newKind === 'esp32' && newHost.trim() ? { espIp: newHost.trim() } : {}),
                  layoutId: newLayout.trim() || 'geodesic-2v-60panel',
                }).then((created) => {
                  onSelectDevice(created.id)
                }),
              )
            }
          >
            <Plus className="size-3.5" aria-hidden />
            Add
          </Button>
        </CardContent>
      </Card>
    </div>
  )
}
