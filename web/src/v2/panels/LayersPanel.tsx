import { useCallback, useEffect, useState } from 'react'
import { Layers, Play, Plus, Radio, RefreshCw, Trash2 } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Slider } from '@/components/ui/slider'
import {
  clearLayers,
  fetchSignals,
  patchLayer,
  removeLayer,
  runCue,
  setSignals,
  triggerFx,
  upsertLayer,
} from '@/v2/client'
import type { BlendMode, CatalogResponse, LayerSummary } from '@/v2/types'

export function LayersPanel({
  deviceId,
  layers,
  catalog,
  onActionDone,
  onError,
}: {
  deviceId: string
  layers: LayerSummary[]
  catalog: CatalogResponse
  onActionDone: () => void
  onError: (msg: string) => void
}) {
  const [signals, setSignalsMap] = useState<Record<string, number>>({})
  const [sigName, setSigName] = useState('custom.pulse')
  const [sigVal, setSigVal] = useState('1.0')
  const [sigDecay, setSigDecay] = useState('0.5')
  const [textInput, setTextInput] = useState('GLOWBE v2')
  const [busy, setBusy] = useState(false)

  const refreshSignals = useCallback(async () => {
    try {
      const resp = await fetchSignals(deviceId)
      setSignalsMap(resp.signals)
    } catch {
      /* ignore transient fetch error */
    }
  }, [deviceId])

  useEffect(() => {
    void refreshSignals()
    const id = window.setInterval(() => {
      void refreshSignals()
    }, 1500)
    return () => window.clearInterval(id)
  }, [refreshSignals])

  const run = async (fn: () => Promise<unknown>) => {
    setBusy(true)
    try {
      await fn()
      onActionDone()
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(false)
    }
  }

  const addQuickLayer = (kind: 'solid' | 'gradient' | 'avatar' | 'text' | 'audioViz') => {
    const id = `studio.${kind}.${Date.now().toString(36).slice(-4)}`
    const sourceByKind: Record<typeof kind, Record<string, unknown>> = {
      solid: { kind: 'solid', color: '#0ea5e9' },
      gradient: { kind: 'gradient', top: '#22d3ee', horizon: '#0f172a', bottom: '#4c1d95' },
      avatar: { kind: 'avatar', emotion: 'happy', palette: 'cobalt' },
      text: {
        kind: 'text',
        content: textInput || 'GLOWBE',
        textColor: '#f8fafc',
        speedDegPerSec: 45,
        pitchDeg: 0,
      },
      audioViz: {
        kind: 'audioViz',
        pattern: 'aurora-globe',
        palette: 'aurora',
        intensity: 1.1,
      },
    }
    const zByKind: Record<typeof kind, number> = {
      solid: 10,
      gradient: 20,
      audioViz: 50,
      avatar: 100,
      text: 320,
    }
    void run(() =>
      upsertLayer(deviceId, {
        id,
        z: zByKind[kind],
        owner: 'studio-web',
        enabled: true,
        opacity: 1,
        blend: kind === 'text' ? 'screen' : 'normal',
        envelope: { fadeInMs: 250, fadeOutMs: 300 },
        source: sourceByKind[kind],
      }),
    )
  }

  const runShowcaseCue = (name: 'celebrate' | 'thinkingDone' | 'auroraIntro') => {
    if (name === 'celebrate') {
      void run(() =>
        runCue(deviceId, {
          id: 'cue.celebrate',
          steps: [
            {
              atMs: 0,
              cmd: 'upsertLayer',
              id: 'cue.avatar',
              z: 150,
              owner: 'studio-web',
              lease: { ttlMs: 4500, onDisconnect: 'keep' },
              envelope: { fadeInMs: 180, fadeOutMs: 450 },
              source: { kind: 'avatar', emotion: 'excited', palette: 'mint' },
            },
            {
              atMs: 50,
              cmd: 'triggerFx',
              layerId: 'cue.fx.1',
              z: 410,
              pulse: {
                kind: 'ring',
                yawDeg: 0,
                pitchDeg: 0,
                color: '#34d399',
                amplitude: 1.4,
                speed: 2.2,
                durationMs: 1400,
              },
            },
            {
              atMs: 550,
              cmd: 'triggerFx',
              layerId: 'cue.fx.2',
              z: 411,
              pulse: {
                kind: 'ring',
                yawDeg: 0,
                pitchDeg: 25,
                color: '#fbbf24',
                amplitude: 1.3,
                speed: 2.5,
                durationMs: 1400,
              },
            },
          ],
        }),
      )
    } else if (name === 'thinkingDone') {
      void run(() =>
        runCue(deviceId, {
          id: 'cue.thinking-done',
          steps: [
            {
              atMs: 0,
              cmd: 'upsertLayer',
              id: 'cue.work',
              z: 120,
              owner: 'studio-web',
              lease: { ttlMs: 5000, onDisconnect: 'keep' },
              source: {
                kind: 'avatar',
                emotion: 'neutral',
                behavior: 'thinkTilt',
                palette: 'violet',
                lookYawDeg: -22,
              },
            },
            {
              atMs: 2200,
              cmd: 'setAvatar',
              layerId: 'cue.work',
              emotion: 'proud',
              palette: 'mint',
              lookYawDeg: 0,
              lookPitchDeg: 5,
            },
            {
              atMs: 2250,
              cmd: 'triggerFx',
              layerId: 'cue.done.fx',
              z: 420,
              pulse: {
                kind: 'flash',
                yawDeg: 0,
                pitchDeg: 0,
                color: '#34d399',
                amplitude: 0.9,
                durationMs: 700,
              },
            },
          ],
        }),
      )
    } else {
      void run(() =>
        runCue(deviceId, {
          id: 'cue.aurora-intro',
          steps: [
            {
              atMs: 0,
              cmd: 'upsertLayer',
              id: 'cue.bg',
              z: 40,
              owner: 'studio-web',
              blend: 'normal',
              lease: { ttlMs: 6000, onDisconnect: 'keep' },
              envelope: { fadeInMs: 400, fadeOutMs: 600 },
              source: { kind: 'shader', code: 'aurora-borealis' },
            },
            {
              atMs: 400,
              cmd: 'upsertLayer',
              id: 'cue.greet',
              z: 350,
              owner: 'studio-web',
              blend: 'screen',
              lease: { ttlMs: 5500, onDisconnect: 'keep' },
              source: {
                kind: 'text',
                content: 'AURORA ONLINE',
                textColor: '#a7f3d0',
                speedDegPerSec: 50,
              },
            },
          ],
        }),
      )
    }
  }

  return (
    <div className="space-y-4">
      <Card>
        <CardHeader className="pb-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <CardTitle className="flex items-center gap-2 text-base">
                <Layers className="size-4 text-cyan-400" aria-hidden />
                Scene Layer Stack ({layers.length})
              </CardTitle>
              <CardDescription>
                Non-exclusive Z-order compositor in Linear RGB. Any owner/tool can coexist.
              </CardDescription>
            </div>
            <Button
              type="button"
              size="sm"
              variant="destructive"
              disabled={busy || layers.length === 0}
              onClick={() => void run(() => clearLayers(deviceId))}
            >
              Clear All
            </Button>
          </div>
        </CardHeader>
        <CardContent className="space-y-3">
          {layers.length === 0 ? (
            <p className="rounded-lg border border-dashed border-border p-4 text-center text-xs text-muted-foreground">
              Scene is empty (black). Add a layer, run a Cue, or choose an Agent State.
            </p>
          ) : (
            <div className="space-y-2">
              {[...layers]
                .sort((a, b) => b.z - a.z)
                .map((layer) => (
                  <div
                    key={layer.id}
                    className="flex flex-col gap-2 rounded-lg border border-border bg-muted/20 p-3 sm:flex-row sm:items-center sm:justify-between"
                  >
                    <div className="min-w-0 space-y-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <Badge variant="outline" className="font-mono text-[10px]">
                          z={layer.z}
                        </Badge>
                        <span className="truncate font-mono text-xs font-semibold">{layer.id}</span>
                        <Badge variant="secondary" className="font-mono text-[10px]">
                          {layer.sourceKind}
                        </Badge>
                        <span className="font-mono text-[10px] text-muted-foreground">
                          by {layer.owner}
                        </span>
                        {layer.ttlRemainingMs != null ? (
                          <span className="font-mono text-[10px] text-amber-400">
                            {(layer.ttlRemainingMs / 1000).toFixed(1)}s
                          </span>
                        ) : null}
                      </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                      <div className="flex w-28 items-center gap-2">
                        <Slider
                          min={0}
                          max={100}
                          step={5}
                          value={[Math.round(layer.opacity * 100)]}
                          onValueChange={(v) => {
                            const next = (v[0] ?? 100) / 100
                            void patchLayer(deviceId, layer.id, { opacity: next })
                              .then(onActionDone)
                              .catch((e) => onError(e instanceof Error ? e.message : String(e)))
                          }}
                          aria-label={`Opacity for ${layer.id}`}
                        />
                        <span className="w-8 text-right font-mono text-[10px] text-muted-foreground">
                          {Math.round(layer.opacity * 100)}%
                        </span>
                      </div>

                      <Select
                        value={layer.blend}
                        onValueChange={(v) =>
                          void run(() => patchLayer(deviceId, layer.id, { blend: v as BlendMode }))
                        }
                      >
                        <SelectTrigger className="h-7 w-28 font-mono text-xs">
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          {catalog.blendModes.map((m) => (
                            <SelectItem key={m} value={m} className="font-mono text-xs">
                              {m}
                            </SelectItem>
                          ))}
                        </SelectContent>
                      </Select>

                      <Button
                        type="button"
                        size="icon-sm"
                        variant="ghost"
                        onClick={() => void run(() => removeLayer(deviceId, layer.id, 300))}
                        aria-label={`Remove ${layer.id}`}
                      >
                        <Trash2 className="size-3.5 text-destructive" aria-hidden />
                      </Button>
                    </div>
                  </div>
                ))}
            </div>
          )}

          <div className="space-y-2 border-t border-border/60 pt-3">
            <div className="flex flex-wrap items-center gap-2">
              <Label className="text-xs text-muted-foreground">Quick Add:</Label>
              {(['gradient', 'avatar', 'audioViz', 'solid'] as const).map((k) => (
                <Button
                  key={k}
                  type="button"
                  size="sm"
                  variant="outline"
                  className="h-7 text-xs"
                  onClick={() => addQuickLayer(k)}
                >
                  <Plus className="size-3" aria-hidden />
                  {k}
                </Button>
              ))}
              <Button
                type="button"
                size="sm"
                variant="outline"
                className="h-7 text-xs"
                onClick={() =>
                  void run(() =>
                    triggerFx(deviceId, {
                      kind: 'ring',
                      yawDeg: 0,
                      pitchDeg: 0,
                      color: '#22d3ee',
                      amplitude: 1.2,
                      speed: 2.0,
                      durationMs: 1400,
                    }),
                  )
                }
              >
                <Plus className="size-3" aria-hidden />
                fx ring
              </Button>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <Input
                value={textInput}
                onChange={(e) => setTextInput(e.target.value)}
                className="h-7 w-48 font-mono text-xs"
                placeholder="Scrolling banner text"
              />
              <Button
                type="button"
                size="sm"
                variant="outline"
                className="h-7 text-xs"
                onClick={() => addQuickLayer('text')}
              >
                <Plus className="size-3" aria-hidden />
                Add Text Band
              </Button>
            </div>
          </div>
        </CardContent>
      </Card>

      <div className="grid gap-4 md:grid-cols-2">
        <Card>
          <CardHeader className="pb-2">
            <CardTitle className="flex items-center gap-2 text-sm">
              <Play className="size-4 text-cyan-400" aria-hidden />
              Declarative Cue Timelines
            </CardTitle>
            <CardDescription>Multi-step animations executed on the render actor clock.</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-wrap gap-2">
            <Button
              type="button"
              size="sm"
              variant="secondary"
              disabled={busy}
              onClick={() => runShowcaseCue('celebrate')}
            >
              Celebrate Cue
            </Button>
            <Button
              type="button"
              size="sm"
              variant="secondary"
              disabled={busy}
              onClick={() => runShowcaseCue('thinkingDone')}
            >
              Thinking → Done
            </Button>
            <Button
              type="button"
              size="sm"
              variant="secondary"
              disabled={busy}
              onClick={() => runShowcaseCue('auroraIntro')}
            >
              Aurora Banner Cue
            </Button>
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="pb-2">
            <div className="flex items-center justify-between">
              <CardTitle className="flex items-center gap-2 text-sm">
                <Radio className="size-4 text-cyan-400" aria-hidden />
                SignalBus (L0 Reactive Params)
              </CardTitle>
              <Button
                type="button"
                size="icon-sm"
                variant="ghost"
                onClick={() => void refreshSignals()}
                aria-label="Refresh signals"
              >
                <RefreshCw className="size-3.5" aria-hidden />
              </Button>
            </div>
          </CardHeader>
          <CardContent className="space-y-3">
            <div className="flex flex-wrap items-center gap-1.5">
              <Input
                value={sigName}
                onChange={(e) => setSigName(e.target.value)}
                className="h-7 w-32 font-mono text-xs"
                placeholder="signal key"
              />
              <Input
                value={sigVal}
                onChange={(e) => setSigVal(e.target.value)}
                className="h-7 w-16 font-mono text-xs"
                placeholder="val"
              />
              <Input
                value={sigDecay}
                onChange={(e) => setSigDecay(e.target.value)}
                className="h-7 w-16 font-mono text-xs"
                placeholder="decay"
              />
              <Button
                type="button"
                size="sm"
                className="h-7 text-xs"
                onClick={() => {
                  const v = Number.parseFloat(sigVal)
                  const d = Number.parseFloat(sigDecay)
                  if (!Number.isFinite(v)) return
                  void run(() =>
                    setSignals(
                      deviceId,
                      { [sigName]: v },
                      Number.isFinite(d) && d > 0 ? d : undefined,
                    ).then(refreshSignals),
                  )
                }}
              >
                Push
              </Button>
            </div>
            <div className="max-h-28 overflow-auto rounded border border-border/70 bg-muted/20 p-2 font-mono text-[11px]">
              {Object.keys(signals).length === 0 ? (
                <span className="text-muted-foreground">No active user/audio signals yet.</span>
              ) : (
                Object.entries(signals)
                  .sort(([a], [b]) => a.localeCompare(b))
                  .map(([k, v]) => (
                    <div key={k} className="flex justify-between">
                      <span className="text-cyan-300">{k}</span>
                      <span>{v.toFixed(3)}</span>
                    </div>
                  ))
              )}
            </div>
          </CardContent>
        </Card>
      </div>
    </div>
  )
}
