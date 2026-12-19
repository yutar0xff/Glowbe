import { useCallback, useMemo, useRef, useState } from 'react'
import { ChevronDown, ChevronRight, Crosshair, Eye, MessageSquare, Sparkles, Volume2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { EMOTION_LABELS, STATE_LABELS, useI18n } from '@/i18n'
import { cn } from '@/lib/utils'
import {
  blinkAvatar,
  notifyAgent,
  patchLayer,
  removeLayer,
  runCue,
  setAgentState,
  stopMediaPlayback,
  triggerFx,
} from '@/v2/client'
import type { CatalogResponse, SceneSnapshot } from '@/v2/types'

const PALETTE_SWATCHES: Record<
  string,
  { bg: string; eye: string; ring: string; noBg?: boolean; labelJa: string; labelEn: string }
> = {
  cobalt: { bg: '#0e2858', eye: '#7ae2ff', ring: '#2ea8ff', labelJa: 'コバルト', labelEn: 'Cobalt' },
  obsidian: { bg: '#0c1220', eye: '#d8f4ff', ring: '#4299e1', labelJa: 'オブシディアン', labelEn: 'Obsidian' },
  ember: { bg: '#3c140c', eye: '#ffdf88', ring: '#ff7034', labelJa: 'アンバー炎', labelEn: 'Ember' },
  mint: { bg: '#0c3024', eye: '#9effd8', ring: '#2dd4bf', labelJa: 'ミント', labelEn: 'Mint' },
  violet: { bg: '#221044', eye: '#eccbff', ring: '#a855f7', labelJa: 'バイオレット', labelEn: 'Violet' },
  amber: { bg: '#381e06', eye: '#fff0b8', ring: '#f59e0b', labelJa: 'アンバー', labelEn: 'Amber' },
  coral: { bg: '#38121e', eye: '#ffd6e4', ring: '#f43f5e', labelJa: 'コーラル', labelEn: 'Coral' },
  void: { bg: '#050507', eye: '#7ceeff', ring: '#00d2ff', noBg: true, labelJa: '無背景シアン', labelEn: 'Void' },
  mono: { bg: '#050507', eye: '#ffffff', ring: '#cbd5e1', noBg: true, labelJa: '無背景モノ', labelEn: 'Mono' },
  neon: { bg: '#050507', eye: '#5fffd8', ring: '#ff30c4', noBg: true, labelJa: '無背景ネオン', labelEn: 'Neon' },
}

export function CompanionView({
  deviceId,
  catalog,
  scene,
  onError,
  onSceneUpdated,
}: {
  deviceId: string | null
  catalog: CatalogResponse | null
  scene: SceneSnapshot | null
  onError: (msg: string | null) => void
  onSceneUpdated: () => void
}) {
  const { t, locale } = useI18n()
  const [themeOverride, setThemeOverride] = useState<'agent' | 'orb' | null>(null)
  const [paletteOverride, setPaletteOverride] = useState<string | null>(null)
  const [emotionOverride, setEmotionOverride] = useState<string | null>(null)
  const [agentStateOverride, setAgentStateOverride] = useState<string | null>(null)
  const [livingIdleOverride, setLivingIdleOverride] = useState<boolean | null>(null)
  const [gaze, setGaze] = useState<{ yaw: number; pitch: number }>({ yaw: 0, pitch: 0 })
  const [voiceOpen, setVoiceOpen] = useState(false)
  const [notifyText, setNotifyText] = useState('Build finished!')
  const draggingRef = useRef(false)

  const agentLayer = useMemo(
    () => scene?.layers.find((l) => l.id === 'agent.base') ?? null,
    [scene],
  )
  const avatarSource =
    agentLayer && agentLayer.sourceKind === 'avatar'
      ? (agentLayer.source as Record<string, unknown>)
      : null

  const currentTheme =
    themeOverride ??
    (typeof avatarSource?.theme === 'string' && avatarSource.theme === 'orb' ? 'orb' : 'agent')
  const currentPalette =
    paletteOverride ??
    (typeof avatarSource?.palette === 'string' ? avatarSource.palette : 'cobalt')
  const currentEmotion =
    emotionOverride ??
    (typeof avatarSource?.emotion === 'string' ? avatarSource.emotion : 'neutral')
  const currentLivingIdle =
    livingIdleOverride ??
    (typeof avatarSource?.livingIdle === 'boolean' ? avatarSource.livingIdle : true)

  const ensureAvatarForeground = useCallback(async () => {
    if (!deviceId) return
    // Clear overriding dev/scene/media layers so the Companion face is always visible immediately.
    const conflicting = (scene?.layers ?? []).filter(
      (l) =>
        l.id === 'shader.lab' ||
        l.id === 'dev.shader' ||
        l.id === 'canvas.studio' ||
        l.id === 'dev.canvas' ||
        l.id === 'media.player' ||
        l.id === 'studio.scene' ||
        l.id === 'studio.audio' ||
        l.id === 'audio.viz',
    )
    await Promise.allSettled([
      ...conflicting.map((l) => removeLayer(deviceId, l.id)),
      stopMediaPlayback(deviceId).catch(() => undefined),
    ])
  }, [deviceId, scene?.layers])

  const handleToggleLivingIdle = async () => {
    if (!deviceId) return
    const next = !currentLivingIdle
    setLivingIdleOverride(next)
    onError(null)
    try {
      await ensureAvatarForeground()
      if (agentLayer && agentLayer.sourceKind === 'avatar') {
        await patchLayer(deviceId, 'agent.base', { sourcePatch: { livingIdle: next } })
      } else {
        await setAgentState(deviceId, {
          state: 'idle',
          theme: currentTheme,
          palette: currentPalette,
        })
        await patchLayer(deviceId, 'agent.base', { sourcePatch: { livingIdle: next } })
      }
      onSceneUpdated()
    } catch (e) {
      setLivingIdleOverride(!next)
      onError(e instanceof Error ? e.message : String(e))
    }
  }

  const handleTheme = async (next: 'agent' | 'orb') => {
    if (!deviceId) return
    setThemeOverride(next)
    onError(null)
    try {
      await ensureAvatarForeground()
      await setAgentState(deviceId, {
        state: agentStateOverride ?? 'idle',
        theme: next,
        palette: currentPalette,
      })
      onSceneUpdated()
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e))
    }
  }

  const handleState = async (st: string) => {
    if (!deviceId) return
    setAgentStateOverride(st)
    onError(null)
    try {
      await ensureAvatarForeground()
      await setAgentState(deviceId, {
        state: st,
        theme: currentTheme,
        palette: currentPalette,
      })
      onSceneUpdated()
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e))
    }
  }

  const handlePalette = async (pal: string) => {
    if (!deviceId) return
    setPaletteOverride(pal)
    onError(null)
    try {
      await ensureAvatarForeground()
      await runCue(deviceId, {
        id: 'studio.palette',
        steps: [{ atMs: 0, cmd: 'setAvatar', layerId: 'agent.base', palette: pal }],
      })
      onSceneUpdated()
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e))
    }
  }

  const handleEmotion = async (emo: string) => {
    if (!deviceId) return
    setEmotionOverride(emo)
    onError(null)
    try {
      await ensureAvatarForeground()
      await runCue(deviceId, {
        id: 'studio.emotion',
        steps: [{ atMs: 0, cmd: 'setAvatar', layerId: 'agent.base', emotion: emo }],
      })
      onSceneUpdated()
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e))
    }
  }

  const pushGaze = (yaw: number, pitch: number) => {
    if (!deviceId) return
    setGaze({ yaw, pitch })
    void runCue(deviceId, {
      id: 'studio.gaze',
      steps: [
        {
          atMs: 0,
          cmd: 'setAvatar',
          layerId: 'agent.base',
          lookYawDeg: yaw,
          lookPitchDeg: pitch,
        },
      ],
    }).catch((e) => onError(e instanceof Error ? e.message : String(e)))
  }

  const handleGazePointer = (clientX: number, clientY: number, rect: DOMRect) => {
    const nx = ((clientX - rect.left) / rect.width) * 2 - 1
    const ny = ((clientY - rect.top) / rect.height) * 2 - 1
    const yaw = Math.round(Math.max(-65, Math.min(65, -nx * 60)))
    const pitch = Math.round(Math.max(-40, Math.min(40, -ny * 36)))
    pushGaze(yaw, pitch)
  }

  const handleBlink = () => {
    if (!deviceId) return
    void blinkAvatar(deviceId).catch((e) => onError(e instanceof Error ? e.message : String(e)))
  }

  const handleSpeakTest = () => {
    if (!deviceId) return
    onError(null)
    void runCue(deviceId, {
      id: 'studio.speak_demo',
      steps: [
        { atMs: 0, cmd: 'setAvatar', layerId: 'agent.base', emotion: 'happy', visemeOpen: 0.72 },
        { atMs: 140, cmd: 'setAvatar', layerId: 'agent.base', visemeOpen: 0.25 },
        { atMs: 280, cmd: 'setAvatar', layerId: 'agent.base', visemeOpen: 0.85 },
        { atMs: 440, cmd: 'setAvatar', layerId: 'agent.base', visemeOpen: 0.35 },
        { atMs: 620, cmd: 'setAvatar', layerId: 'agent.base', visemeOpen: 0.0 },
      ],
    }).catch((e) => onError(e instanceof Error ? e.message : String(e)))
  }

  const handleSendNotify = () => {
    if (!deviceId || !notifyText.trim()) return
    onError(null)
    void notifyAgent(deviceId, {
      message: notifyText.trim(),
      level: 'info',
      ttlMs: 4200,
    }).catch((e) => onError(e instanceof Error ? e.message : String(e)))
  }

  const emotions = catalog?.emotions ?? Object.keys(EMOTION_LABELS)
  const states = catalog?.agentStates ?? Object.keys(STATE_LABELS)
  const palettes = catalog?.palettes ?? Object.keys(PALETTE_SWATCHES)

  return (
    <div className="space-y-5">
      {/* Living Idle + Theme Row */}
      <div className="rounded-xl border border-border bg-card p-3.5 shadow-sm">
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0 space-y-0.5">
            <div className="flex items-center gap-1.5 text-sm font-semibold">
              <Sparkles className="h-4 w-4 shrink-0 text-cyan-400" />
              <span className="truncate">{t('companion.livingIdle')}</span>
            </div>
            <p className="text-xs leading-relaxed text-muted-foreground">
              {t('companion.livingIdleDesc')}
            </p>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={currentLivingIdle}
            disabled={!deviceId}
            onClick={handleToggleLivingIdle}
            className={cn(
              'relative mt-0.5 inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full border transition-colors',
              currentLivingIdle
                ? 'border-cyan-400/50 bg-cyan-500'
                : 'border-border bg-muted',
            )}
          >
            <span
              className={cn(
                'inline-block h-4.5 w-4.5 rounded-full bg-white shadow-sm transition-transform',
                currentLivingIdle ? 'translate-x-5.5' : 'translate-x-0.5',
              )}
            />
          </button>
        </div>

        <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-3">
          <span className="text-xs font-medium text-muted-foreground">{t('companion.theme')}</span>
          <div className="inline-flex rounded-lg border border-border bg-muted/40 p-0.5">
            {(['agent', 'orb'] as const).map((thm) => (
              <button
                key={thm}
                type="button"
                disabled={!deviceId}
                onClick={() => handleTheme(thm)}
                className={cn(
                  'rounded-md px-3 py-1 text-xs font-medium transition',
                  currentTheme === thm
                    ? 'bg-primary text-primary-foreground shadow-sm'
                    : 'text-muted-foreground hover:text-foreground',
                )}
              >
                {thm === 'agent' ? t('companion.themeAgent') : t('companion.themeOrb')}
              </button>
            ))}
          </div>
        </div>
      </div>

      {/* Color Palettes */}
      <section className="space-y-2.5">
        <div className="flex flex-wrap items-baseline justify-between gap-2">
          <h3 className="text-xs font-semibold tracking-wider text-muted-foreground uppercase">
            {t('companion.palettes')}
          </h3>
          <span className="text-[11px] text-muted-foreground">{t('companion.palettesNoBgHint')}</span>
        </div>
        <div className="grid grid-cols-[repeat(auto-fill,minmax(108px,1fr))] gap-2">
          {palettes.map((pal) => {
            const sw = PALETTE_SWATCHES[pal] ?? {
              bg: '#162033',
              eye: '#ffffff',
              ring: '#38bdf8',
              labelJa: pal,
              labelEn: pal,
            }
            const active = currentPalette === pal
            return (
              <button
                key={pal}
                type="button"
                disabled={!deviceId}
                onClick={() => handlePalette(pal)}
                className={cn(
                  'flex min-w-0 items-center gap-2 rounded-xl border px-2.5 py-2 text-left transition',
                  active
                    ? 'border-primary bg-primary/12 text-foreground ring-1 ring-primary/40'
                    : 'border-border bg-card hover:border-border/80 hover:bg-accent/50',
                )}
              >
                <span
                  className={cn(
                    'flex h-5 w-5 shrink-0 items-center justify-center rounded-full border',
                    sw.noBg ? 'border-white/40 ring-1 ring-black' : 'border-white/20',
                  )}
                  style={{ backgroundColor: sw.bg }}
                >
                  <span
                    className="h-2.5 w-2.5 rounded-full"
                    style={{
                      backgroundColor: sw.eye,
                      boxShadow: `0 0 6px ${sw.ring}`,
                    }}
                  />
                </span>
                <span className="min-w-0 truncate text-xs font-medium">
                  {locale === 'ja' ? sw.labelJa : sw.labelEn}
                </span>
              </button>
            )
          })}
        </div>
      </section>

      {/* Emotions Grid (15) */}
      <section className="space-y-2.5">
        <h3 className="text-xs font-semibold tracking-wider text-muted-foreground uppercase">
          {t('companion.emotions')}
        </h3>
        <div className="grid grid-cols-[repeat(auto-fill,minmax(104px,1fr))] gap-2">
          {emotions.map((emo) => {
            const active = currentEmotion === emo
            const lbl = EMOTION_LABELS[emo]
            return (
              <button
                key={emo}
                type="button"
                disabled={!deviceId}
                onClick={() => handleEmotion(emo)}
                className={cn(
                  'min-w-0 truncate rounded-xl border px-3 py-2 text-center text-xs font-medium transition',
                  active
                    ? 'border-primary bg-primary text-primary-foreground shadow-sm'
                    : 'border-border bg-card text-foreground hover:bg-accent/60',
                )}
              >
                {lbl ? lbl[locale] : emo}
              </button>
            )
          })}
        </div>
      </section>

      {/* AI States */}
      <section className="space-y-2.5">
        <h3 className="text-xs font-semibold tracking-wider text-muted-foreground uppercase">
          {t('companion.states')}
        </h3>
        <div className="grid grid-cols-[repeat(auto-fill,minmax(100px,1fr))] gap-2">
          {states.map((st) => {
            const active = agentStateOverride === st
            const lbl = STATE_LABELS[st]
            return (
              <button
                key={st}
                type="button"
                disabled={!deviceId}
                onClick={() => handleState(st)}
                className={cn(
                  'min-w-0 truncate rounded-lg border px-2.5 py-1.5 text-center text-xs font-medium transition',
                  active
                    ? 'border-primary bg-primary/15 text-primary'
                    : 'border-border bg-card/70 text-muted-foreground hover:bg-accent/50 hover:text-foreground',
                )}
              >
                {lbl ? lbl[locale] : st}
              </button>
            )
          })}
        </div>
      </section>

      {/* Full-width Gaze Pad */}
      <section className="rounded-xl border border-border bg-card p-3.5 shadow-sm">
        <div className="mb-2.5 flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-xs font-semibold">
            <Crosshair className="h-3.5 w-3.5 text-cyan-400" />
            <span>{t('companion.gazeTitle')}</span>
          </div>
          <span className="font-mono text-[11px] tabular-nums text-muted-foreground">
            yaw {gaze.yaw}° · pitch {gaze.pitch}°
          </span>
        </div>

        <div
          role="slider"
          aria-label={t('companion.gazeTitle')}
          aria-valuenow={gaze.yaw}
          tabIndex={0}
          onPointerDown={(e) => {
            draggingRef.current = true
            e.currentTarget.setPointerCapture(e.pointerId)
            handleGazePointer(e.clientX, e.clientY, e.currentTarget.getBoundingClientRect())
          }}
          onPointerMove={(e) => {
            if (!draggingRef.current) return
            handleGazePointer(e.clientX, e.clientY, e.currentTarget.getBoundingClientRect())
          }}
          onPointerUp={() => {
            draggingRef.current = false
          }}
          className="relative h-36 w-full cursor-crosshair touch-none overflow-hidden rounded-xl border border-border/80 bg-[#06090f]"
        >
          <div className="pointer-events-none absolute inset-x-0 top-1/2 h-px bg-white/10" />
          <div className="pointer-events-none absolute inset-y-0 left-1/2 w-px bg-white/10" />
          <div className="pointer-events-none absolute top-2 left-2.5 text-[10px] text-white/45">L</div>
          <div className="pointer-events-none absolute top-2 right-2.5 text-[10px] text-white/45">R</div>
          <div
            className="pointer-events-none absolute h-4 w-4 -translate-x-1/2 -translate-y-1/2 rounded-full border border-white bg-cyan-400 shadow-[0_0_14px_#22d3ee]"
            style={{
              left: `${((1 - gaze.yaw / 60) / 2) * 100}%`,
              top: `${((1 - gaze.pitch / 36) / 2) * 100}%`,
            }}
          />
        </div>

        <div className="mt-2.5 flex flex-wrap gap-2">
          <Button
            type="button"
            size="sm"
            variant="secondary"
            disabled={!deviceId}
            onClick={() => pushGaze(0, 0)}
            className="h-8 flex-1 text-xs"
          >
            {t('companion.gazeCenter')}
          </Button>
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={!deviceId}
            onClick={handleBlink}
            className="h-8 flex-1 gap-1 text-xs"
          >
            <Eye className="h-3.5 w-3.5" />
            <span>{t('companion.blink')}</span>
          </Button>
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={!deviceId}
            onClick={() => {
              if (!deviceId) return
              void triggerFx(deviceId, { kind: 'ring', yawDeg: 0, pitchDeg: 0, color: '#22d3ee' })
            }}
            className="h-8 gap-1 text-xs"
          >
            <Sparkles className="h-3.5 w-3.5" />
            <span>FX</span>
          </Button>
        </div>
      </section>

      {/* Collapsible Voice & Notification Tester */}
      <section className="rounded-xl border border-border bg-card">
        <button
          type="button"
          onClick={() => setVoiceOpen((v) => !v)}
          className="flex w-full items-center justify-between px-3.5 py-2.5 text-left text-xs font-semibold"
        >
          <span className="flex items-center gap-1.5">
            <MessageSquare className="h-3.5 w-3.5 text-muted-foreground" />
            <span>{t('companion.voiceNotify')}</span>
          </span>
          {voiceOpen ? (
            <ChevronDown className="h-4 w-4 text-muted-foreground" />
          ) : (
            <ChevronRight className="h-4 w-4 text-muted-foreground" />
          )}
        </button>
        {voiceOpen && (
          <div className="space-y-3 border-t border-border/70 p-3.5">
            <div className="flex gap-2">
              <Button
                type="button"
                size="sm"
                variant="secondary"
                disabled={!deviceId}
                onClick={handleSpeakTest}
                className="h-8 gap-1.5 text-xs"
              >
                <Volume2 className="h-3.5 w-3.5" />
                <span>{t('companion.voiceTest')}</span>
              </Button>
            </div>
            <div className="flex gap-2">
              <Input
                value={notifyText}
                onChange={(e) => setNotifyText(e.target.value)}
                placeholder={t('companion.notifyPlaceholder')}
                className="h-8 min-w-0 flex-1 text-xs"
              />
              <Button
                type="button"
                size="sm"
                disabled={!deviceId || !notifyText.trim()}
                onClick={handleSendNotify}
                className="h-8 shrink-0 text-xs"
              >
                {t('companion.send')}
              </Button>
            </div>
          </div>
        )}
      </section>
    </div>
  )
}
