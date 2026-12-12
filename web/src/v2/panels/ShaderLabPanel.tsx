import { useState } from 'react'
import { Code2, Play, Square } from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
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
import { NumberSliderRow } from '@/components/NumberSliderRow'
import { removeLayer, runShader } from '@/v2/client'
import type { BlendMode, CatalogResponse } from '@/v2/types'

export function ShaderLabPanel({
  deviceId,
  catalog,
  onActionDone,
}: {
  deviceId: string
  catalog: CatalogResponse
  onActionDone: () => void
}) {
  const firstPreset = catalog.shaderPresets[0]
  const [selectedPresetId, setSelectedPresetId] = useState<string>(firstPreset?.id ?? '')
  const [code, setCode] = useState<string>(
    firstPreset?.code ??
      'let wave = sin(az * 4.0 + t * 2.0 + y * 3.0) * 0.5 + 0.5;\nhsv(wave * 0.35 + 0.45, 0.85, 0.9)',
  )
  const [layerId, setLayerId] = useState('shader.lab')
  const [zIndex, setZIndex] = useState('10')
  const [blend, setBlend] = useState<BlendMode>('normal')
  const [params, setParams] = useState<number[]>(
    firstPreset?.defaultParams ?? [1, 0.5, 0, 0, 0, 0, 0, 0],
  )
  const [busy, setBusy] = useState(false)
  const [compileErr, setCompileErr] = useState<string | null>(null)
  const [statusOk, setStatusOk] = useState<string | null>(null)

  const applyShader = async (nextParams = params, nextCode = code, nextBlend = blend) => {
    setBusy(true)
    setCompileErr(null)
    setStatusOk(null)
    try {
      const z = Number.parseInt(zIndex, 10)
      await runShader(deviceId, {
        id: layerId.trim() || 'shader.lab',
        z: Number.isFinite(z) ? z : 10,
        blend: nextBlend,
        codeOrPreset: nextCode,
        params: nextParams,
      })
      setStatusOk('Compiled & running on sphere')
      onActionDone()
    } catch (e) {
      setCompileErr(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(false)
    }
  }

  const stopShader = async () => {
    setBusy(true)
    setCompileErr(null)
    try {
      await removeLayer(deviceId, layerId.trim() || 'shader.lab', 250)
      setStatusOk('Stopped shader layer')
      onActionDone()
    } catch (e) {
      setCompileErr(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="space-y-4">
      <Card>
        <CardHeader className="pb-3">
          <CardTitle className="flex items-center gap-2 text-base">
            <Code2 className="size-4 text-cyan-400" aria-hidden />
            Spherical Shader DSL Lab (L2 Code-as-Light)
          </CardTitle>
          <CardDescription>
            Pure-Rust safe bytecode VM running per-LED on the 3D sphere at device FPS.
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="flex flex-wrap gap-1.5">
            {catalog.shaderPresets.map((preset) => (
              <Button
                key={preset.id}
                type="button"
                size="sm"
                variant={selectedPresetId === preset.id ? 'default' : 'outline'}
                className="h-7 text-xs"
                onClick={() => {
                  setSelectedPresetId(preset.id)
                  setCode(preset.code)
                  setParams([...preset.defaultParams])
                  void applyShader([...preset.defaultParams], preset.code)
                }}
              >
                {preset.displayName}
              </Button>
            ))}
          </div>

          <div className="grid gap-3 sm:grid-cols-[1fr_84px_110px_auto]">
            <div className="space-y-1">
              <Label htmlFor="shader-layer-id" className="text-xs">
                Layer ID
              </Label>
              <Input
                id="shader-layer-id"
                value={layerId}
                onChange={(e) => setLayerId(e.target.value)}
                className="h-8 font-mono text-xs"
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="shader-z" className="text-xs">
                Z-Order
              </Label>
              <Input
                id="shader-z"
                value={zIndex}
                onChange={(e) => setZIndex(e.target.value)}
                className="h-8 font-mono text-xs"
              />
            </div>
            <div className="space-y-1">
              <Label className="text-xs">Blend</Label>
              <Select
                value={blend}
                onValueChange={(v) => {
                  const nb = v as BlendMode
                  setBlend(nb)
                  void applyShader(params, code, nb)
                }}
              >
                <SelectTrigger className="h-8 font-mono text-xs">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {(['normal', 'add', 'screen'] as const).map((m) => (
                    <SelectItem key={m} value={m} className="font-mono text-xs">
                      {m}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="flex items-end gap-1.5">
              <Button
                type="button"
                size="sm"
                disabled={busy}
                className="h-8"
                onClick={() => void applyShader()}
              >
                <Play className="size-3.5" aria-hidden />
                Run
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={busy}
                className="h-8"
                onClick={() => void stopShader()}
              >
                <Square className="size-3" aria-hidden />
                Stop
              </Button>
            </div>
          </div>

          <textarea
            value={code}
            onChange={(e) => setCode(e.target.value)}
            rows={10}
            spellCheck={false}
            aria-label="Spherical shader source"
            className="w-full rounded-lg border border-border bg-[#070b14] p-3 font-mono text-xs leading-relaxed text-slate-100 focus:border-cyan-500 focus:outline-none"
          />

          {compileErr ? (
            <Alert variant="destructive">
              <AlertDescription className="font-mono text-xs whitespace-pre-wrap">
                {compileErr}
              </AlertDescription>
            </Alert>
          ) : statusOk ? (
            <p className="font-mono text-xs text-emerald-400">{statusOk}</p>
          ) : null}

          <div className="grid gap-3 sm:grid-cols-2">
            {[0, 1, 2, 3].map((idx) => (
              <NumberSliderRow
                key={idx}
                id={`shader-p${idx}`}
                label={`p${idx}`}
                min={-2}
                max={2}
                step={0.05}
                value={params[idx] ?? 0}
                onCommit={(val) => {
                  const next = [...params]
                  next[idx] = val
                  setParams(next)
                  void applyShader(next, code)
                }}
              />
            ))}
          </div>

          <div className="rounded-lg border border-border/70 bg-muted/20 p-3 text-[11px] leading-relaxed text-muted-foreground">
            <p className="font-semibold text-foreground">Uniforms &amp; Builtins</p>
            <p className="mt-1 font-mono">
              pi, tau, t, time, dir, x, y, z, uv, u, v, az, el, rms, low, bass, mid, high, onset,
              speech, pitch, p0..p7
            </p>
            <p className="mt-1 font-mono">
              vec2, vec3, vec4, hsv, sin, cos, tan, asin, acos, atan2, abs, sign, floor, ceil,
              fract, exp, log, sqrt, pow, min, max, step, clamp, mix, smoothstep, length,
              normalize, dot, cross, distance, noise3, fbm3
            </p>
          </div>
        </CardContent>
      </Card>
    </div>
  )
}
