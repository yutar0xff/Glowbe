import { useCallback, useEffect, useMemo, useState } from 'react'
import { AudioLines, Check, Globe2, Mic, Moon, Sparkles, Type } from 'lucide-react'
import {
  isTabIngestCapturing,
  startTabIngest,
  stopTabIngest,
  subscribeTabIngest,
  tabIngestSupported,
} from '@/audio/tabIngestSession'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { useI18n } from '@/i18n'
import { cn } from '@/lib/utils'
import {
  clearLayers,
  fetchAudioInputs,
  removeLayer,
  runShader,
  selectAudioInput,
  setAgentState,
  stopMediaPlayback,
  triggerFx,
  upsertLayer,
} from '@/v2/client'
import type { AudioInputsResponse } from '@/v2/types'

type ScenePreset = {
  id: string
  ja: string
  en: string
  descJa: string
  descEn: string
  accent: string
  run: (deviceId: string) => Promise<void>
}

export function ScenesView({
  deviceId,
  onError,
  onSceneUpdated,
}: {
  deviceId: string | null
  onError: (msg: string | null) => void
  onSceneUpdated: () => void
}) {
  const { t, locale } = useI18n()
  const [activeSceneId, setActiveSceneId] = useState<string | null>(null)
  const [bannerText, setBannerText] = useState('GLOWBE STUDIO')
  const [audioInputs, setAudioInputs] = useState<AudioInputsResponse | null>(null)
  const [tabAudioActive, setTabAudioActive] = useState(() => isTabIngestCapturing())

  useEffect(() => {
    void fetchAudioInputs()
      .then(setAudioInputs)
      .catch(() => undefined)
    return subscribeTabIngest(() => setTabAudioActive(isTabIngestCapturing()))
  }, [])

  const applyShaderScene = useCallback(
    async (presetId: string) => {
      if (!deviceId) return
      await clearLayers(deviceId)
      await stopMediaPlayback(deviceId).catch(() => undefined)
      await runShader(deviceId, {
        id: 'studio.scene',
        z: 10,
        blend: 'normal',
        codeOrPreset: presetId,
      })
    },
    [deviceId],
  )

  const presets = useMemo<ScenePreset[]>(
    () => [
      {
        id: 'living-agent',
        ja: 'ライブ Agent',
        en: 'Living Agent',
        descJa: 'キョロキョロ見回し＆微表情つき相棒モード',
        descEn: 'Autonomous companion with look-around & micro-expressions',
        accent: 'from-cyan-500/30 to-blue-600/20',
        run: async (id) => {
          await clearLayers(id)
          await stopMediaPlayback(id).catch(() => undefined)
          await setAgentState(id, { state: 'idle', theme: 'agent', palette: 'cobalt' })
        },
      },
      {
        id: 'void-eyes',
        ja: '無背景シアン瞳',
        en: 'Floating Cyan Eyes',
        descJa: '黒背景に目とヘッドリングのみ浮かび上がる演出',
        descEn: 'Pure black globe with glowing eyes & halo ring',
        accent: 'from-slate-800 to-cyan-500/25',
        run: async (id) => {
          await clearLayers(id)
          await stopMediaPlayback(id).catch(() => undefined)
          await setAgentState(id, { state: 'idle', theme: 'agent', palette: 'void' })
        },
      },
      {
        id: 'aurora-night',
        ja: 'オーロラの夜',
        en: 'Aurora Night',
        descJa: '極光を揺らす穏やかな環境シェーダー',
        descEn: 'Drifting polar aurora curtain shader',
        accent: 'from-emerald-500/30 to-cyan-500/25',
        run: async () => applyShaderScene('aurora-borealis'),
      },
      {
        id: 'solar-plasma',
        ja: 'ソーラープラズマ',
        en: 'Solar Plasma',
        descJa: 'うねる温色のプラズマ波動',
        descEn: 'Vibrant flowing plasma wave pattern',
        accent: 'from-amber-500/35 to-rose-500/25',
        run: async () => applyShaderScene('solar-plasma'),
      },
      {
        id: 'ocean-calm',
        ja: 'オーシャンカーム',
        en: 'Ocean Calm',
        descJa: '深海の光の揺らぎを球面に投影',
        descEn: 'Deep underwater sunlight ripples',
        accent: 'from-sky-500/30 to-teal-500/25',
        run: async () => applyShaderScene('ocean-calm'),
      },
      {
        id: 'earth-globe',
        ja: '地球儀グリッド',
        en: 'Earth Day/Night',
        descJa: '昼夜の境界線が輝く地球ビジュアル',
        descEn: 'Planet Earth day & night terminator shader',
        accent: 'from-blue-500/30 to-emerald-500/25',
        run: async () => applyShaderScene('earth-daynight'),
      },
      {
        id: 'audio-nebula',
        ja: '音響ネビュラ',
        en: 'Audio Nebula',
        descJa: '音に反応して全天球が脈打つオービタル演出',
        descEn: '360° orbital sound-reactive light field',
        accent: 'from-fuchsia-500/30 to-cyan-500/25',
        run: async (id) => {
          await clearLayers(id)
          await stopMediaPlayback(id).catch(() => undefined)
          await upsertLayer(id, {
            id: 'studio.audio',
            z: 20,
            opacity: 1,
            blend: 'normal',
            source: { kind: 'audioViz', pattern: 'orbital-spectrum', palette: 'nebula' },
          })
        },
      },
      {
        id: 'music-spectrum',
        ja: 'ミュージック・スペクトラム',
        en: 'Music Spectrum',
        descJa: '天頂へ広がるラジアル音響スペクトラム',
        descEn: 'Radial frequency spectrum reactive to host audio',
        accent: 'from-violet-500/30 to-emerald-400/25',
        run: async (id) => {
          await clearLayers(id)
          await stopMediaPlayback(id).catch(() => undefined)
          await upsertLayer(id, {
            id: 'studio.audio',
            z: 20,
            opacity: 1,
            blend: 'normal',
            source: { kind: 'audioViz', pattern: 'radial-spectrum', palette: 'aurora' },
          })
        },
      },
      {
        id: 'thinking-vortex',
        ja: '思考中オーラ',
        en: 'Thinking Vortex',
        descJa: 'AIが深く思考しているような集中演出',
        descEn: 'Rotating violet thinking vortex shader',
        accent: 'from-purple-500/30 to-indigo-600/25',
        run: async () => applyShaderScene('thinking-vortex'),
      },
      {
        id: 'nightlight-sleep',
        ja: 'おやすみナイトライト',
        en: 'Nightlight Sleep',
        descJa: '控えめな輝きでゆっくり呼吸するスリープモード',
        descEn: 'Gentle dimmed breathing sleep expression',
        accent: 'from-slate-700/40 to-indigo-900/40',
        run: async (id) => {
          await clearLayers(id)
          await stopMediaPlayback(id).catch(() => undefined)
          await setAgentState(id, { state: 'sleeping', theme: 'agent', palette: 'obsidian' })
        },
      },
    ],
    [applyShaderScene],
  )

  const handleRunPreset = async (preset: ScenePreset) => {
    if (!deviceId) return
    onError(null)
    setActiveSceneId(preset.id)
    try {
      await preset.run(deviceId)
      onSceneUpdated()
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e))
    }
  }

  const handleSendBanner = async () => {
    if (!deviceId || !bannerText.trim()) return
    onError(null)
    try {
      await upsertLayer(deviceId, {
        id: 'studio.banner',
        z: 45,
        opacity: 1,
        blend: 'add',
        lease: { ttlMs: 8000 },
        source: {
          kind: 'text',
          content: bannerText.trim(),
          textColor: '#22d3ee',
          speedDegPerSec: 90,
          pitchDeg: 18,
          textSizeDeg: 110,
        },
      })
      onSceneUpdated()
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e))
    }
  }

  const handleClearBanner = async () => {
    if (!deviceId) return
    await removeLayer(deviceId, 'studio.banner').catch(() => undefined)
    onSceneUpdated()
  }

  const handleToggleTabAudio = () => {
    if (tabAudioActive) {
      stopTabIngest()
    } else {
      void startTabIngest().catch((e) => onError(e instanceof Error ? e.message : String(e)))
    }
  }

  return (
    <div className="space-y-5">
      <div className="space-y-1">
        <h2 className="text-sm font-semibold">{t('scenes.title')}</h2>
        <p className="text-xs text-muted-foreground">{t('scenes.desc')}</p>
      </div>

      <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
        {presets.map((preset) => {
          const active = activeSceneId === preset.id
          const icon =
            preset.id.includes('audio') || preset.id.includes('music') ? (
              <AudioLines className="h-4 w-4 text-cyan-400" />
            ) : preset.id.includes('nightlight') ? (
              <Moon className="h-4 w-4 text-indigo-300" />
            ) : preset.id.includes('earth') ? (
              <Globe2 className="h-4 w-4 text-emerald-400" />
            ) : (
              <Sparkles className="h-4 w-4 text-cyan-400" />
            )

          return (
            <button
              key={preset.id}
              type="button"
              disabled={!deviceId}
              onClick={() => void handleRunPreset(preset)}
              className={cn(
                'group relative flex flex-col justify-between overflow-hidden rounded-xl border p-3.5 text-left transition',
                active
                  ? 'border-primary bg-primary/10 ring-1 ring-primary/40'
                  : 'border-border bg-card hover:border-primary/40 hover:bg-accent/40',
              )}
            >
              <div
                className={cn(
                  'pointer-events-none absolute inset-0 bg-gradient-to-br opacity-40 transition-opacity group-hover:opacity-65',
                  preset.accent,
                )}
              />
              <div className="relative flex items-start justify-between gap-2">
                <div className="flex items-center gap-2">
                  <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-background/70 backdrop-blur-sm">
                    {icon}
                  </span>
                  <span className="text-sm font-semibold">
                    {locale === 'ja' ? preset.ja : preset.en}
                  </span>
                </div>
                {active && <Check className="h-4 w-4 shrink-0 text-primary" />}
              </div>
              <p className="relative mt-2 text-xs leading-relaxed text-muted-foreground">
                {locale === 'ja' ? preset.descJa : preset.descEn}
              </p>
            </button>
          )
        })}
      </div>

      {/* Custom Text Banner + Audio Tuning */}
      <section className="space-y-3 rounded-xl border border-border bg-card p-3.5 shadow-sm">
        <div className="flex items-center gap-1.5 text-xs font-semibold">
          <Type className="h-3.5 w-3.5 text-cyan-400" />
          <span>{t('scenes.customText')}</span>
        </div>

        <div className="flex gap-2">
          <Input
            value={bannerText}
            onChange={(e) => setBannerText(e.target.value)}
            placeholder={t('scenes.textPlaceholder')}
            className="h-8 min-w-0 flex-1 text-xs"
          />
          <Button
            type="button"
            size="sm"
            disabled={!deviceId || !bannerText.trim()}
            onClick={() => void handleSendBanner()}
            className="h-8 shrink-0 text-xs"
          >
            {t('scenes.showText')}
          </Button>
          <Button
            type="button"
            size="sm"
            variant="ghost"
            disabled={!deviceId}
            onClick={() => void handleClearBanner()}
            className="h-8 shrink-0 text-xs"
          >
            ×
          </Button>
        </div>

        <div className="flex flex-wrap items-center gap-2 border-t border-border/60 pt-3">
          {audioInputs && audioInputs.inputs.length > 0 && (
            <div className="flex min-w-[180px] flex-1 items-center gap-2">
              <Mic className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
              <Select
                value={audioInputs.selectedInputId ?? '__default__'}
                onValueChange={(val) => {
                  void selectAudioInput(val === '__default__' ? null : val).then(setAudioInputs)
                }}
              >
                <SelectTrigger className="h-8 flex-1 text-xs">
                  <SelectValue placeholder={t('scenes.audioInput')} />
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
          )}

          {tabIngestSupported() && (
            <Button
              type="button"
              size="sm"
              variant={tabAudioActive ? 'destructive' : 'outline'}
              onClick={handleToggleTabAudio}
              className="h-8 gap-1.5 text-xs"
            >
              <AudioLines className="h-3.5 w-3.5" />
              <span>{tabAudioActive ? t('scenes.tabAudioStop') : t('scenes.tabAudioStart')}</span>
            </Button>
          )}
        </div>

        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            size="sm"
            variant="ghost"
            disabled={!deviceId}
            onClick={() => {
              if (!deviceId) return
              void triggerFx(deviceId, {
                kind: 'ring',
                yawDeg: 0,
                pitchDeg: 0,
                color: '#22d3ee',
                amplitude: 1.4,
                speed: 2.2,
                durationMs: 1600,
              })
            }}
            className="h-7 gap-1 px-2 text-xs text-muted-foreground"
          >
            <Sparkles className="h-3 w-3" />
            <span>Ripple Ring</span>
          </Button>
        </div>
      </section>
    </div>
  )
}
