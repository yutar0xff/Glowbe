import { useCallback, useEffect, useState } from 'react'
import { Music, PenTool, Play, Trash2, Volume2, VolumeX } from 'lucide-react'
import {
  isTabIngestCapturing,
  startTabIngest,
  stopTabIngest,
  subscribeTabIngest,
  tabIngestSupported,
} from '@/audio/tabIngestSession'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Label } from '@/components/ui/label'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import {
  drawCanvas,
  fetchAudioInputs,
  removeLayer,
  selectAudioInput,
  upsertLayer,
} from '@/v2/client'
import type { AudioInputsResponse, CatalogResponse } from '@/v2/types'

const CANVAS_TEMPLATES: { name: string; background?: string; primitives: Record<string, unknown>[] }[] = [
  {
    name: 'Compass & Progress Ring',
    background: '#050b16',
    primitives: [
      { kind: 'fillBand', minPitchDeg: -10, maxPitchDeg: 10, color: '#0f2942', alpha: 0.65, softnessDeg: 8 },
      { kind: 'progressRing', pitchDeg: 35, progress: 0.72, thicknessDeg: 5, activeColor: '#22d3ee', trackColor: '#1e293b', startYawDeg: -90 },
      { kind: 'dot', yawDeg: 0, pitchDeg: 0, radiusDeg: 8, color: '#38bdf8', softnessDeg: 4 },
      { kind: 'ring', yawDeg: 0, pitchDeg: 0, radiusDeg: 22, thicknessDeg: 3, color: '#a78bfa' },
    ],
  },
  {
    name: 'Orbit Arcs',
    background: '#030712',
    primitives: [
      { kind: 'gradientCap', yawDeg: 0, pitchDeg: 90, radiusDeg: 65, centerColor: '#0ea5e9', edgeColor: '#030712' },
      { kind: 'polyline', points: [[-60, -10], [0, 28], [60, -10], [0, -35]], thicknessDeg: 3, color: '#34d399', closed: true },
      { kind: 'dot', yawDeg: 0, pitchDeg: 28, radiusDeg: 6, color: '#fde047', softnessDeg: 3 },
    ],
  },
]

export function CanvasLabPanel({
  deviceId,
  catalog,
  onActionDone,
  onError,
}: {
  deviceId: string
  catalog: CatalogResponse
  onActionDone: () => void
  onError: (msg: string) => void
}) {
  const [canvasJson, setCanvasJson] = useState(() =>
    JSON.stringify(CANVAS_TEMPLATES[0]!.primitives, null, 2),
  )
  const [canvasBg, setCanvasBg] = useState(CANVAS_TEMPLATES[0]!.background ?? '#050b16')
  const [audioInputs, setAudioInputs] = useState<AudioInputsResponse | null>(null)
  const [audioPattern, setAudioPattern] = useState(catalog.audioPatterns[0] ?? 'radial-spectrum')
  const [audioPalette, setAudioPalette] = useState(catalog.audioPalettes[0] ?? 'aurora')
  const [tabCapturing, setTabCapturing] = useState(() => isTabIngestCapturing())
  const [busy, setBusy] = useState(false)

  const refreshAudio = useCallback(async () => {
    try {
      const audioResp = await fetchAudioInputs()
      setAudioInputs(audioResp)
    } catch {
      /* ignore transient fetch failure */
    }
  }, [])

  useEffect(() => {
    void refreshAudio()
    return subscribeTabIngest(() => setTabCapturing(isTabIngestCapturing()))
  }, [refreshAudio])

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

  return (
    <div className="space-y-4">
      <Card>
        <CardHeader className="pb-3">
          <CardTitle className="flex items-center gap-2 text-base">
            <PenTool className="size-4 text-cyan-400" aria-hidden />
            Declarative Spherical Canvas (L3 Vector / SDF)
          </CardTitle>
          <CardDescription>
            Primitives: <code className="font-mono">dot</code>, <code className="font-mono">ring</code>,{' '}
            <code className="font-mono">polyline</code>, <code className="font-mono">fillBand</code>,{' '}
            <code className="font-mono">progressRing</code>, <code className="font-mono">gradientCap</code>.
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-3">
          <div className="flex flex-wrap items-center gap-2">
            {CANVAS_TEMPLATES.map((tpl) => (
              <Button
                key={tpl.name}
                type="button"
                size="sm"
                variant="outline"
                className="h-7 text-xs"
                onClick={() => {
                  setCanvasBg(tpl.background ?? '#050b16')
                  setCanvasJson(JSON.stringify(tpl.primitives, null, 2))
                  void run(() =>
                    drawCanvas(deviceId, {
                      id: 'canvas.studio',
                      z: 200,
                      background: tpl.background,
                      backgroundAlpha: 1,
                      primitives: tpl.primitives,
                    }),
                  )
                }}
              >
                {tpl.name}
              </Button>
            ))}
            <div className="ml-auto flex gap-1.5">
              <Button
                type="button"
                size="sm"
                variant="ghost"
                disabled={busy}
                className="h-7 text-xs"
                onClick={() => void run(() => removeLayer(deviceId, 'canvas.studio'))}
              >
                <Trash2 className="size-3.5" aria-hidden />
                Clear
              </Button>
              <Button
                type="button"
                size="sm"
                disabled={busy}
                className="h-7 text-xs"
                onClick={() => {
                  try {
                    const parsed = JSON.parse(canvasJson) as Record<string, unknown>[]
                    if (!Array.isArray(parsed)) throw new Error('Canvas primitives must be a JSON array')
                    void run(() =>
                      drawCanvas(deviceId, {
                        id: 'canvas.studio',
                        z: 200,
                        background: canvasBg,
                        backgroundAlpha: 1,
                        primitives: parsed,
                      }),
                    )
                  } catch (e) {
                    onError(e instanceof Error ? e.message : String(e))
                  }
                }}
              >
                <Play className="size-3.5" aria-hidden />
                Draw Canvas
              </Button>
            </div>
          </div>
          <textarea
            value={canvasJson}
            onChange={(e) => setCanvasJson(e.target.value)}
            rows={9}
            spellCheck={false}
            aria-label="Canvas primitives JSON"
            className="w-full rounded-lg border border-border bg-[#070b14] p-3 font-mono text-xs text-slate-100 focus:border-cyan-500 focus:outline-none"
          />
        </CardContent>
      </Card>

      <Card>
        <CardHeader className="pb-2">
          <CardTitle className="flex items-center gap-2 text-sm">
            <Music className="size-4 text-cyan-400" aria-hidden />
            Audio Ingest &amp; Visualizer Layer
          </CardTitle>
        </CardHeader>
        <CardContent className="space-y-3">
          {audioInputs ? (
            <div className="space-y-1">
              <Label className="text-xs">Runtime Audio Input ({audioInputs.platform})</Label>
              <Select
                value={audioInputs.selectedInputId ?? '__default__'}
                onValueChange={(v) =>
                  void run(() =>
                    selectAudioInput(v === '__default__' ? null : v).then(setAudioInputs),
                  )
                }
              >
                <SelectTrigger className="h-8 text-xs">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="__default__">System Default</SelectItem>
                  {audioInputs.inputs.map((inp) => (
                    <SelectItem key={inp.id} value={inp.id}>
                      {inp.name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
          ) : null}

          <div className="grid grid-cols-2 gap-2">
            <div className="space-y-1">
              <Label className="text-xs">Pattern</Label>
              <Select value={audioPattern} onValueChange={setAudioPattern}>
                <SelectTrigger className="h-8 font-mono text-xs">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {catalog.audioPatterns.map((p) => (
                    <SelectItem key={p} value={p} className="font-mono text-xs">
                      {p}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="space-y-1">
              <Label className="text-xs">Palette</Label>
              <Select value={audioPalette} onValueChange={setAudioPalette}>
                <SelectTrigger className="h-8 font-mono text-xs">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {catalog.audioPalettes.map((p) => (
                    <SelectItem key={p} value={p} className="font-mono text-xs">
                      {p}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
          </div>

          <div className="flex flex-wrap gap-2">
            <Button
              type="button"
              size="sm"
              disabled={busy}
              onClick={() =>
                void run(() =>
                  upsertLayer(deviceId, {
                    id: 'audio.viz',
                    z: 50,
                    owner: 'studio-web',
                    enabled: true,
                    opacity: 1,
                    blend: 'normal',
                    source: {
                      kind: 'audioViz',
                      pattern: audioPattern,
                      palette: audioPalette,
                      intensity: 1.2,
                    },
                  }),
                )
              }
            >
              Activate AudioViz Layer
            </Button>
            {tabIngestSupported() ? (
              <Button
                type="button"
                size="sm"
                variant={tabCapturing ? 'destructive' : 'outline'}
                onClick={() => {
                  if (tabCapturing) {
                    stopTabIngest()
                  } else {
                    void startTabIngest().catch((e) =>
                      onError(e instanceof Error ? e.message : String(e)),
                    )
                  }
                }}
              >
                {tabCapturing ? (
                  <>
                    <VolumeX className="size-3.5" aria-hidden />
                    Stop Tab Audio
                  </>
                ) : (
                  <>
                    <Volume2 className="size-3.5" aria-hidden />
                    Capture Tab Audio
                  </>
                )}
              </Button>
            ) : null}
          </div>
        </CardContent>
      </Card>
    </div>
  )
}
