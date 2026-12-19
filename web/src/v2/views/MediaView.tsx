import { useCallback, useEffect, useRef, useState } from 'react'
import {
  AlertCircle,
  Compass,
  Film,
  Globe,
  Image as ImageIcon,
  Loader2,
  Monitor,
  Play,
  PlayCircle,
  RotateCcw,
  Sliders,
  Square,
  Trash2,
  Upload,
  Volume2,
} from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { useI18n } from '@/i18n'
import { cn } from '@/lib/utils'
import {
  deleteMediaItem,
  fetchMediaLibrary,
  mediaAudioUrl,
  mediaThumbUrl,
  patchMediaProjection,
  playMediaItem,
  playYoutubeUrl,
  stopMediaPlayback,
  uploadMediaFile,
} from '@/v2/client'
import { CompactSlider } from '@/v2/components/CompactSlider'
import type { MediaItem, MediaPlaybackState, ProjectionMode, ProjectionSettings } from '@/v2/types'

const DEFAULT_PROJECTION: ProjectionSettings = {
  projection: 'window',
  scale: 1,
  yawDeg: 0,
  pitchDeg: 0,
  ambientFill: true,
  mirror: false,
  gamma: 1.0,
  brightness: 1.0,
  saturation: 1.0,
}

export function MediaView({
  deviceId,
  onError,
  onSceneUpdated,
}: {
  deviceId: string | null
  onError: (msg: string | null) => void
  onSceneUpdated: () => void
}) {
  const { t } = useI18n()
  const [items, setItems] = useState<MediaItem[]>([])
  const [playback, setPlayback] = useState<MediaPlaybackState | null>(null)
  const [projection, setProjection] = useState<ProjectionSettings>(DEFAULT_PROJECTION)
  const [youtubeUrl, setYoutubeUrl] = useState('')
  const [uploadPct, setUploadPct] = useState<number | null>(null)
  const [busyAction, setBusyAction] = useState<'upload' | 'youtube' | 'play' | null>(null)
  const [dragOver, setDragOver] = useState(false)
  const [speakerAudioOn, setSpeakerAudioOn] = useState(false)
  const fileInputRef = useRef<HTMLInputElement | null>(null)

  const reload = useCallback(
    async (syncProjection = true) => {
      try {
        const res = await fetchMediaLibrary()
        setItems(res.items)
        setPlayback(res.playback)
        if (syncProjection) {
          setProjection({ ...DEFAULT_PROJECTION, ...res.playback.projection })
        }
      } catch (e) {
        onError(e instanceof Error ? e.message : String(e))
      }
    },
    [onError],
  )

  useEffect(() => {
    void reload(true)
  }, [reload])

  // Poll backend loading phase & frame counter while busy or buffering/resolving
  const shouldPoll =
    busyAction !== null ||
    playback?.phase === 'resolving' ||
    playback?.phase === 'extractingThumb' ||
    playback?.phase === 'buffering'

  useEffect(() => {
    if (!shouldPoll) return
    const timer = window.setInterval(() => {
      void fetchMediaLibrary()
        .then((res) => {
          setItems(res.items)
          setPlayback(res.playback)
        })
        .catch(() => undefined)
    }, 650)
    return () => window.clearInterval(timer)
  }, [shouldPoll])

  const handleFile = async (file: File) => {
    setBusyAction('upload')
    setUploadPct(0)
    onError(null)
    try {
      const res = await uploadMediaFile(file, {
        deviceId: deviceId ?? undefined,
        autoPlay: true,
        projection: projection.projection,
        onProgress: (pct) => setUploadPct(pct),
      })
      setPlayback(res.playback)
      setProjection({ ...DEFAULT_PROJECTION, ...res.playback.projection })
      setSpeakerAudioOn(res.playback.audioAvailable)
      await reload(false)
      onSceneUpdated()
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e))
    } finally {
      setBusyAction(null)
      setUploadPct(null)
    }
  }

  const handleYoutubePlay = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!youtubeUrl.trim()) return
    setBusyAction('youtube')
    onError(null)
    try {
      const next = await playYoutubeUrl({
        url: youtubeUrl.trim(),
        deviceId: deviceId ?? undefined,
        ...projection,
      })
      setPlayback(next)
      setSpeakerAudioOn(next.audioAvailable)
      await reload(false)
      onSceneUpdated()
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err))
      await reload(false)
    } finally {
      setBusyAction(null)
    }
  }

  const handlePlayItem = async (item: MediaItem) => {
    setBusyAction('play')
    onError(null)
    try {
      const next = await playMediaItem({
        itemId: item.id,
        deviceId: deviceId ?? undefined,
        ...DEFAULT_PROJECTION,
        ...item.defaultProjection,
      })
      setPlayback(next)
      setProjection({ ...DEFAULT_PROJECTION, ...next.projection })
      setSpeakerAudioOn(next.audioAvailable)
      onSceneUpdated()
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err))
      await reload(false)
    } finally {
      setBusyAction(null)
    }
  }

  const handleStop = async () => {
    setSpeakerAudioOn(false)
    onError(null)
    try {
      const next = await stopMediaPlayback(deviceId ?? undefined)
      setPlayback(next)
      onSceneUpdated()
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err))
    }
  }

  const updateProjection = async (patch: Partial<ProjectionSettings>) => {
    const merged = { ...projection, ...patch }
    setProjection(merged)
    try {
      const next = await patchMediaProjection({
        deviceId: deviceId ?? undefined,
        ...patch,
      })
      setPlayback(next)
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err))
    }
  }

  const handleDelete = async (itemId: string) => {
    onError(null)
    try {
      await deleteMediaItem(itemId)
      if (playback?.itemId === itemId) {
        setSpeakerAudioOn(false)
      }
      await reload(false)
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err))
    }
  }

  const projectionCards: {
    mode: ProjectionMode
    title: string
    desc: string
    icon: React.ReactNode
  }[] = [
    {
      mode: 'window',
      title: t('media.projWindow'),
      desc: t('media.projWindowDesc'),
      icon: <Monitor className="h-4 w-4 text-cyan-400" />,
    },
    {
      mode: 'wrap',
      title: t('media.projWrap'),
      desc: t('media.projWrapDesc'),
      icon: <Compass className="h-4 w-4 text-emerald-400" />,
    },
    {
      mode: 'dome',
      title: t('media.projDome'),
      desc: t('media.projDomeDesc'),
      icon: <Globe className="h-4 w-4 text-violet-400" />,
    },
    {
      mode: 'equirect',
      title: t('media.projEquirect'),
      desc: t('media.projEquirectDesc'),
      icon: <Globe className="h-4 w-4 text-amber-400" />,
    },
  ]

  const phaseLabel = (): string | null => {
    if (busyAction === 'upload') {
      if (uploadPct !== null && uploadPct < 100) {
        return `${t('media.phaseUploading')} (${uploadPct}%)`
      }
      return t('media.phaseExtractingThumb')
    }
    if (playback?.phase === 'resolving' || busyAction === 'youtube') {
      return t('media.phaseResolving')
    }
    if (playback?.phase === 'extractingThumb') {
      return t('media.phaseExtractingThumb')
    }
    if (playback?.phase === 'buffering' || busyAction === 'play') {
      return t('media.phaseBuffering')
    }
    if (playback?.phase === 'error') {
      return t('media.phaseError')
    }
    if (playback?.playing) {
      return t('media.phasePlaying')
    }
    return null
  }

  const isLoadingPhase =
    busyAction !== null ||
    playback?.phase === 'resolving' ||
    playback?.phase === 'extractingThumb' ||
    playback?.phase === 'buffering'

  const statusHeading = phaseLabel()
  const showBanner = Boolean(statusHeading || playback?.playing || playback?.phase === 'error')

  return (
    <div className="space-y-5">
      {/* Live Multi-Stage Status / Now Playing Card */}
      {showBanner && (
        <div
          className={cn(
            'rounded-xl border p-3.5 shadow-sm',
            playback?.phase === 'error'
              ? 'border-destructive/50 bg-destructive/10'
              : 'border-cyan-500/40 bg-cyan-500/10',
          )}
        >
          <div className="flex items-start justify-between gap-2">
            <div className="min-w-0">
              <div
                className={cn(
                  'flex items-center gap-1.5 text-[11px] font-semibold tracking-wider uppercase',
                  playback?.phase === 'error' ? 'text-destructive' : 'text-cyan-400',
                )}
              >
                {playback?.phase === 'error' ? (
                  <AlertCircle className="h-3.5 w-3.5 shrink-0" />
                ) : isLoadingPhase ? (
                  <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin" />
                ) : (
                  <span className="h-2 w-2 animate-pulse rounded-full bg-cyan-400" />
                )}
                <span className="truncate">{statusHeading}</span>
                {playback?.playing && playback.framesRendered > 1 && (
                  <span className="ml-1 font-mono text-[10px] text-muted-foreground tabular-nums">
                    ({playback.framesRendered}f)
                  </span>
                )}
              </div>
              {playback?.title && (
                <p className="mt-0.5 truncate text-sm font-semibold">{playback.title}</p>
              )}
              {uploadPct !== null && busyAction === 'upload' && (
                <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-background/60">
                  <div
                    className="h-full bg-cyan-400 transition-all duration-200"
                    style={{ width: `${Math.min(100, Math.max(4, uploadPct))}%` }}
                  />
                </div>
              )}
            </div>
            {playback?.playing && (
              <Button
                type="button"
                size="sm"
                variant="destructive"
                onClick={() => void handleStop()}
                className="h-8 shrink-0 gap-1 text-xs"
              >
                <Square className="h-3 w-3 fill-current" />
                <span>{t('media.stop')}</span>
              </Button>
            )}
          </div>

          {playback?.error && (
            <p className="mt-2 break-words font-mono text-xs text-destructive">{playback.error}</p>
          )}

          {playback?.playing && playback.audioAvailable && (
            <div className="mt-3 space-y-2 border-t border-cyan-500/20 pt-2.5">
              <div className="flex items-center justify-between gap-2">
                <span className="flex items-center gap-1.5 text-xs font-medium">
                  <Volume2 className="h-3.5 w-3.5 text-cyan-400" />
                  <span>{t('media.audioSpeaker')}</span>
                </span>
                <Button
                  type="button"
                  size="sm"
                  variant={speakerAudioOn ? 'secondary' : 'outline'}
                  onClick={() => setSpeakerAudioOn((v) => !v)}
                  className="h-7 px-2.5 text-xs"
                >
                  {speakerAudioOn ? 'ON' : 'OFF'}
                </Button>
              </div>
              {speakerAudioOn && (
                <audio
                  key={playback.itemId}
                  controls
                  autoPlay
                  src={`${mediaAudioUrl()}?t=${encodeURIComponent(playback.itemId ?? 'live')}`}
                  className="h-8 w-full"
                />
              )}
            </div>
          )}
        </div>
      )}

      {/* Upload Dropzone */}
      <div
        onDragOver={(e) => {
          e.preventDefault()
          setDragOver(true)
        }}
        onDragLeave={() => setDragOver(false)}
        onDrop={(e) => {
          e.preventDefault()
          setDragOver(false)
          const f = e.dataTransfer.files?.[0]
          if (f) void handleFile(f)
        }}
        className={cn(
          'rounded-xl border-2 border-dashed p-4 text-center transition',
          dragOver
            ? 'border-cyan-400 bg-cyan-500/10'
            : 'border-border bg-card/70 hover:border-primary/40',
        )}
      >
        <input
          ref={fileInputRef}
          type="file"
          accept="image/*,video/*"
          className="hidden"
          onChange={(e) => {
            const f = e.target.files?.[0]
            if (f) void handleFile(f)
            e.target.value = ''
          }}
        />
        <Upload className="mx-auto h-6 w-6 text-cyan-400" />
        <p className="mt-2 text-sm font-semibold">{t('media.uploadTitle')}</p>
        <p className="mt-1 text-xs text-muted-foreground">{t('media.uploadDesc')}</p>
        <Button
          type="button"
          size="sm"
          disabled={busyAction !== null}
          onClick={() => fileInputRef.current?.click()}
          className="mt-3 h-8 text-xs"
        >
          {busyAction === 'upload'
            ? uploadPct !== null && uploadPct < 100
              ? `${t('media.phaseUploading')} (${uploadPct}%)`
              : t('media.uploading')
            : t('media.chooseFile')}
        </Button>
      </div>

      {/* YouTube Direct Play */}
      <form
        onSubmit={(e) => void handleYoutubePlay(e)}
        className="space-y-2 rounded-xl border border-border bg-card p-3.5 shadow-sm"
      >
        <div className="flex items-center gap-1.5 text-xs font-semibold">
          <PlayCircle className="h-4 w-4 text-rose-500" />
          <span>{t('media.youtubeTitle')}</span>
        </div>
        <div className="flex gap-2">
          <Input
            type="url"
            value={youtubeUrl}
            onChange={(e) => setYoutubeUrl(e.target.value)}
            placeholder={t('media.youtubePlaceholder')}
            className="h-9 min-w-0 flex-1 text-xs"
          />
          <Button
            type="submit"
            size="sm"
            disabled={busyAction !== null || !youtubeUrl.trim()}
            className="h-9 shrink-0 px-4 text-xs"
          >
            {busyAction === 'youtube' ? t('media.resolvingYt') : t('media.playUrl')}
          </Button>
        </div>
      </form>

      {/* 4 Spherical Mapping Modes + Real-time Adjust */}
      <section className="space-y-3 rounded-xl border border-border bg-card p-3.5 shadow-sm">
        <h3 className="text-xs font-semibold tracking-wider text-muted-foreground uppercase">
          {t('media.projectionTitle')}
        </h3>

        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
          {projectionCards.map((card) => {
            const active = projection.projection === card.mode
            return (
              <button
                key={card.mode}
                type="button"
                onClick={() => void updateProjection({ projection: card.mode })}
                className={cn(
                  'flex items-start gap-2.5 rounded-xl border p-2.5 text-left transition',
                  active
                    ? 'border-primary bg-primary/12 ring-1 ring-primary/40'
                    : 'border-border bg-background/40 hover:bg-accent/40',
                )}
              >
                <span className="mt-0.5 shrink-0">{card.icon}</span>
                <div className="min-w-0">
                  <div className="truncate text-xs font-semibold">{card.title}</div>
                  <div className="text-[11px] leading-snug text-muted-foreground">{card.desc}</div>
                </div>
              </button>
            )
          })}
        </div>

        <div className="space-y-3 border-t border-border/60 pt-3">
          <CompactSlider
            label={t('media.scale')}
            value={projection.scale}
            min={0.35}
            max={2.4}
            step={0.05}
            unit="×"
            decimals={2}
            onChange={(v) => setProjection((p) => ({ ...p, scale: v }))}
            onCommit={(v) => void updateProjection({ scale: v })}
          />
          <CompactSlider
            label={t('media.yaw')}
            value={projection.yawDeg}
            min={-180}
            max={180}
            step={2}
            unit="°"
            onChange={(v) => setProjection((p) => ({ ...p, yawDeg: v }))}
            onCommit={(v) => void updateProjection({ yawDeg: v })}
          />
          <CompactSlider
            label={t('media.pitch')}
            value={projection.pitchDeg}
            min={-65}
            max={65}
            step={2}
            unit="°"
            onChange={(v) => setProjection((p) => ({ ...p, pitchDeg: v }))}
            onCommit={(v) => void updateProjection({ pitchDeg: v })}
          />

          <div className="flex flex-wrap gap-2 pt-1">
            <Button
              type="button"
              size="sm"
              variant={projection.ambientFill ? 'secondary' : 'outline'}
              onClick={() => void updateProjection({ ambientFill: !projection.ambientFill })}
              className="h-8 flex-1 text-xs"
            >
              {t('media.ambientFill')}: {projection.ambientFill ? 'ON' : 'OFF'}
            </Button>
            <Button
              type="button"
              size="sm"
              variant={projection.mirror ? 'secondary' : 'outline'}
              onClick={() => void updateProjection({ mirror: !projection.mirror })}
              className="h-8 flex-1 text-xs"
            >
              {t('media.mirror')}: {projection.mirror ? 'ON' : 'OFF'}
            </Button>
          </div>
        </div>
      </section>

      {/* Media Tone & Gamma Correction */}
      <section className="space-y-3 rounded-xl border border-border bg-card p-3.5 shadow-sm">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-xs font-semibold tracking-wider text-muted-foreground uppercase">
            <Sliders className="h-3.5 w-3.5 text-cyan-400" />
            <span>{t('media.toneTitle')}</span>
          </div>
          <Button
            type="button"
            size="sm"
            variant="ghost"
            onClick={() =>
              void updateProjection({ gamma: 1.0, brightness: 1.0, saturation: 1.0 })
            }
            className="h-6 gap-1 px-2 text-[11px] text-muted-foreground"
          >
            <RotateCcw className="h-3 w-3" />
            <span>{t('media.resetTone')}</span>
          </Button>
        </div>

        <p className="text-[11px] text-muted-foreground">{t('media.toneHint')}</p>

        <CompactSlider
          label={t('media.gamma')}
          value={projection.gamma}
          min={0.4}
          max={2.4}
          step={0.05}
          decimals={2}
          onChange={(v) => setProjection((p) => ({ ...p, gamma: v }))}
          onCommit={(v) => void updateProjection({ gamma: v })}
        />
        <CompactSlider
          label={t('media.toneBrightness')}
          value={projection.brightness}
          min={0.2}
          max={2.0}
          step={0.05}
          unit="×"
          decimals={2}
          onChange={(v) => setProjection((p) => ({ ...p, brightness: v }))}
          onCommit={(v) => void updateProjection({ brightness: v })}
        />
        <CompactSlider
          label={t('media.saturation')}
          value={projection.saturation}
          min={0.0}
          max={2.0}
          step={0.05}
          unit="×"
          decimals={2}
          onChange={(v) => setProjection((p) => ({ ...p, saturation: v }))}
          onCommit={(v) => void updateProjection({ saturation: v })}
        />
      </section>

      {/* Media Library */}
      <section className="space-y-2.5">
        <h3 className="text-xs font-semibold tracking-wider text-muted-foreground uppercase">
          {t('media.libraryTitle')}
        </h3>
        {items.length === 0 ? (
          <p className="rounded-xl border border-dashed border-border p-4 text-center text-xs text-muted-foreground">
            {t('media.libraryEmpty')}
          </p>
        ) : (
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {items.map((item) => {
              const active = playback?.playing && playback.itemId === item.id
              return (
                <div
                  key={item.id}
                  className={cn(
                    'flex items-center gap-2.5 rounded-xl border bg-card p-2 transition',
                    active ? 'border-cyan-400 ring-1 ring-cyan-400/30' : 'border-border',
                  )}
                >
                  <div className="flex h-12 w-16 shrink-0 items-center justify-center overflow-hidden rounded-lg bg-[#05070b]">
                    {item.thumbRel ? (
                      <img
                        src={mediaThumbUrl(item.id)}
                        alt={item.title}
                        className="h-full w-full object-cover"
                      />
                    ) : item.kind === 'youtube' ? (
                      <PlayCircle className="h-5 w-5 text-rose-500" />
                    ) : item.kind === 'video' ? (
                      <Film className="h-5 w-5 text-cyan-400" />
                    ) : (
                      <ImageIcon className="h-5 w-5 text-emerald-400" />
                    )}
                  </div>

                  <div className="min-w-0 flex-1">
                    <p className="truncate text-xs font-semibold">{item.title}</p>
                    <p className="font-mono text-[10px] text-muted-foreground uppercase">
                      {item.kind} · {item.defaultProjection.projection}
                    </p>
                  </div>

                  <div className="flex shrink-0 items-center gap-1">
                    <Button
                      type="button"
                      size="icon"
                      variant={active ? 'default' : 'secondary'}
                      disabled={busyAction !== null}
                      onClick={() => void handlePlayItem(item)}
                      className="h-8 w-8"
                      aria-label="Play media"
                    >
                      <Play className="h-3.5 w-3.5 fill-current" />
                    </Button>
                    <Button
                      type="button"
                      size="icon"
                      variant="ghost"
                      onClick={() => void handleDelete(item.id)}
                      className="h-8 w-8 text-muted-foreground hover:text-destructive"
                      aria-label="Delete media"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                </div>
              )
            })}
          </div>
        )}
      </section>
    </div>
  )
}
