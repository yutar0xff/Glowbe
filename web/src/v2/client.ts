import { useCallback, useEffect, useRef, useState } from 'react'
import { API_BASE, formatRuntimeError, resolveGlowbeWsUrl } from '@/api'
import type { LayoutUvResponse } from '@/types'
import type {
  AudioInputsResponse,
  AudioSnapshot,
  BlendMode,
  CatalogResponse,
  DeviceKind,
  DeviceListEntry,
  DeviceListResponse,
  MediaItem,
  MediaLibraryResponse,
  MediaPlaybackState,
  PixelFormat,
  ProjectionMode,
  RuntimeEvent,
  SceneSnapshot,
  TelemetrySnapshot,
} from './types'

async function reqJson<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${API_BASE}${path}`, {
    ...init,
    headers: {
      ...(init?.body && !(init.body instanceof FormData) ? { 'Content-Type': 'application/json' } : {}),
      ...init?.headers,
    },
  })
  if (!res.ok) {
    const text = await res.text()
    let parsedError: string | undefined
    try {
      const body = JSON.parse(text) as { error?: string }
      if (body.error) parsedError = body.error
    } catch {
      /* ignore JSON parse failure */
    }
    if (parsedError) throw new Error(parsedError)
    throw new Error(text || `HTTP ${res.status}`)
  }
  return (await res.json()) as T
}

export async function fetchHealth(): Promise<boolean> {
  try {
    const res = await fetch(`${API_BASE}/health`)
    return res.ok
  } catch {
    return false
  }
}

export function fetchCatalog(): Promise<CatalogResponse> {
  return reqJson('/v2/catalog')
}

export function fetchDevices(): Promise<DeviceListResponse> {
  return reqJson('/v2/devices')
}

export function createDevice(body: {
  displayName: string
  kind: DeviceKind
  deviceUid?: string
  espIp?: string
  mdnsHostname?: string
  layoutId?: string
  outputFps?: number
  pixelFormat?: PixelFormat
  lowLatency?: boolean
  masterBrightness?: number
  frontYawDeg?: number
  ledGamma?: number
  colorBalance?: [number, number, number]
}): Promise<DeviceListEntry> {
  return reqJson('/v2/devices', { method: 'POST', body: JSON.stringify(body) })
}

export function patchDevice(
  deviceId: string,
  body: {
    displayName?: string
    espIp?: string
    mdnsHostname?: string
    layoutId?: string
    outputFps?: number
    pixelFormat?: PixelFormat
    lowLatency?: boolean
    masterBrightness?: number
    frontYawDeg?: number
    ledGamma?: number
    colorBalance?: [number, number, number]
  },
): Promise<DeviceListEntry> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}`, {
    method: 'PATCH',
    body: JSON.stringify(body),
  })
}

export function deleteDevice(deviceId: string): Promise<{ ok: boolean }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}`, { method: 'DELETE' })
}

export function fetchScene(deviceId: string): Promise<SceneSnapshot> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/scene`)
}

export function fetchDeviceUv(deviceId: string): Promise<LayoutUvResponse> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/uv`)
}

export function setBrightness(deviceId: string, brightness: number): Promise<{ ok: boolean }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/brightness`, {
    method: 'POST',
    body: JSON.stringify({ brightness }),
  })
}

export function setIdentify(deviceId: string, enable: boolean): Promise<{ ok: boolean }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/identify`, {
    method: 'POST',
    body: JSON.stringify({ enable }),
  })
}

export function upsertLayer(deviceId: string, layer: Record<string, unknown>): Promise<{ ok: boolean }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/layers`, {
    method: 'POST',
    body: JSON.stringify(layer),
  })
}

export function patchLayer(
  deviceId: string,
  layerId: string,
  patch: {
    z?: number
    enabled?: boolean
    opacity?: number
    blend?: BlendMode
    sourcePatch?: Record<string, unknown>
  },
): Promise<{ ok: boolean }> {
  return reqJson(
    `/v2/devices/${encodeURIComponent(deviceId)}/layers/${encodeURIComponent(layerId)}`,
    {
      method: 'PATCH',
      body: JSON.stringify({ id: layerId, ...patch }),
    },
  )
}

export function removeLayer(
  deviceId: string,
  layerId: string,
  fadeOutMs?: number,
): Promise<{ ok: boolean }> {
  const q = fadeOutMs != null ? `?fadeOutMs=${fadeOutMs}` : ''
  return reqJson(
    `/v2/devices/${encodeURIComponent(deviceId)}/layers/${encodeURIComponent(layerId)}${q}`,
    { method: 'DELETE' },
  )
}

export function clearLayers(deviceId: string, owner?: string): Promise<{ ok: boolean }> {
  const q = owner ? `?owner=${encodeURIComponent(owner)}` : ''
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/layers${q}`, { method: 'DELETE' })
}

export function runCue(deviceId: string, cue: Record<string, unknown>): Promise<{ ok: boolean; cueId: string }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/cues`, {
    method: 'POST',
    body: JSON.stringify(cue),
  })
}

export function triggerFx(
  deviceId: string,
  body: {
    kind: 'ring' | 'spot' | 'flash'
    yawDeg: number
    pitchDeg: number
    color: string
    amplitude?: number
    speed?: number
    durationMs?: number
    sigmaDeg?: number
  },
): Promise<{ ok: boolean }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/fx`, {
    method: 'POST',
    body: JSON.stringify(body),
  })
}

export function fetchSignals(deviceId: string): Promise<{ signals: Record<string, number> }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/signals`)
}

export function setSignals(
  deviceId: string,
  signals: Record<string, number>,
  decayPerSec?: number,
): Promise<{ ok: boolean }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/signals`, {
    method: 'POST',
    body: JSON.stringify({ signals, ...(decayPerSec != null ? { decayPerSec } : {}) }),
  })
}

export function setAgentState(
  deviceId: string,
  body: {
    state: string
    theme?: string
    palette?: string
    message?: string
    progress?: number
    ttlMs?: number
  },
): Promise<{ ok: boolean }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/agent/state`, {
    method: 'POST',
    body: JSON.stringify(body),
  })
}

export function expressAvatar(
  deviceId: string,
  body: {
    emotion: string
    palette?: string
    lookYawDeg?: number
    lookPitchDeg?: number
  },
): Promise<{ ok: boolean }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/agent/express`, {
    method: 'POST',
    body: JSON.stringify(body),
  })
}

export function blinkAvatar(deviceId: string): Promise<{ ok: boolean }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/agent/blink`, {
    method: 'POST',
    body: JSON.stringify({}),
  })
}

export function notifyAgent(
  deviceId: string,
  body: {
    message?: string
    level: 'info' | 'success' | 'warning' | 'error'
    ttlMs?: number
  },
): Promise<{ ok: boolean }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/agent/notify`, {
    method: 'POST',
    body: JSON.stringify(body),
  })
}

export function runShader(
  deviceId: string,
  body: {
    id?: string
    z?: number
    blend?: BlendMode
    codeOrPreset: string
    params?: number[]
    ttlMs?: number
  },
): Promise<{ ok: boolean; layerId: string }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/shader`, {
    method: 'POST',
    body: JSON.stringify(body),
  })
}

export function drawCanvas(
  deviceId: string,
  body: {
    id?: string
    z?: number
    background?: string
    backgroundAlpha?: number
    primitives: Record<string, unknown>[]
    ttlMs?: number
  },
): Promise<{ ok: boolean; layerId: string }> {
  return reqJson(`/v2/devices/${encodeURIComponent(deviceId)}/canvas`, {
    method: 'POST',
    body: JSON.stringify(body),
  })
}

export function fetchAudioInputs(): Promise<AudioInputsResponse> {
  return reqJson('/v2/audio/inputs')
}

export function selectAudioInput(inputId: string | null): Promise<AudioInputsResponse> {
  return reqJson('/v2/audio/input', {
    method: 'POST',
    body: JSON.stringify({ inputId }),
  })
}

export function fetchAudioSnapshot(): Promise<AudioSnapshot> {
  return reqJson('/v2/audio/snapshot')
}

export function snapshotPngUrl(deviceId: string, view: 'front' | 'equirect' = 'front'): string {
  return `${API_BASE}/v2/devices/${encodeURIComponent(deviceId)}/snapshot.png?view=${view}&t=${Date.now()}`
}

export type WsStatus = 'connecting' | 'connected' | 'disconnected'

export function useGlowbeV2(activeDeviceId: string | null) {
  const [wsStatus, setWsStatus] = useState<WsStatus>('disconnected')
  const [previewFps, setPreviewFps] = useState(0)
  const [telemetry, setTelemetry] = useState<TelemetrySnapshot | null>(null)
  const [scene, setScene] = useState<SceneSnapshot | null>(null)
  const [uv, setUv] = useState<LayoutUvResponse | null>(null)
  const [error, setError] = useState<string | null>(null)

  const [liveRgb, setLiveRgb] = useState<Uint8Array | null>(null)
  const liveRgbRef = useRef<Uint8Array | null>(null)

  const refreshScene = useCallback(async () => {
    if (!activeDeviceId) return
    try {
      const next = await fetchScene(activeDeviceId)
      setScene(next)
      setTelemetry(next.telemetry)
      setError(null)
    } catch (e) {
      setError(formatRuntimeError(e))
    }
  }, [activeDeviceId])

  useEffect(() => {
    if (!activeDeviceId) {
      setUv(null)
      setScene(null)
      setTelemetry(null)
      liveRgbRef.current = null
      setLiveRgb(null)
      return
    }

    let cancelled = false
    void (async () => {
      try {
        const [uvResp, sceneResp] = await Promise.all([
          fetchDeviceUv(activeDeviceId),
          fetchScene(activeDeviceId),
        ])
        if (cancelled) return
        setUv(uvResp)
        setScene(sceneResp)
        setTelemetry(sceneResp.telemetry)
        const buf = new Uint8Array(uvResp.leds.length * 3)
        liveRgbRef.current = buf
        setLiveRgb(buf)
        setError(null)
      } catch (e) {
        if (!cancelled) setError(formatRuntimeError(e))
      }
    })()

    return () => {
      cancelled = true
    }
  }, [activeDeviceId])

  useEffect(() => {
    if (!activeDeviceId) {
      setWsStatus('disconnected')
      return
    }

    let disposed = false
    let ws: WebSocket | null = null
    let reconnectTimer = 0
    let framesSinceTick = 0
    let lastTick = performance.now()

    const fpsTimer = window.setInterval(() => {
      const now = performance.now()
      const dt = Math.max(0.1, (now - lastTick) / 1000)
      setPreviewFps(Math.round(framesSinceTick / dt))
      framesSinceTick = 0
      lastTick = now
    }, 500)

    const connect = () => {
      if (disposed) return
      setWsStatus('connecting')
      const url = resolveGlowbeWsUrl(activeDeviceId, '/v2/ws')
      ws = new WebSocket(`${url}${url.includes('?') ? '&' : '?'}owner=studio-web`)
      ws.binaryType = 'arraybuffer'

      ws.onopen = () => {
        if (disposed || !ws) return
        setWsStatus('connected')
        ws.send(
          JSON.stringify({
            jsonrpc: '2.0',
            id: 1,
            method: 'subscribe',
            params: { preview: true, events: true },
          }),
        )
      }

      ws.onmessage = (ev) => {
        if (disposed) return
        if (ev.data instanceof ArrayBuffer) {
          const bytes = new Uint8Array(ev.data)
          // GB2B header: [0..4]="GB2B", [4]=0x81 PREVIEW_FRAME, [5..9]=seq u32, [9..11]=ledCount u16, [11..]=RGB888
          if (
            bytes.length >= 11 &&
            bytes[0] === 0x47 &&
            bytes[1] === 0x42 &&
            bytes[2] === 0x32 &&
            bytes[3] === 0x42 &&
            bytes[4] === 0x81
          ) {
            const ledCount = bytes[9]! | (bytes[10]! << 8)
            const expectedLen = ledCount * 3
            if (bytes.length >= 11 + expectedLen) {
              if (!liveRgbRef.current || liveRgbRef.current.length !== expectedLen) {
                const buf = new Uint8Array(expectedLen)
                liveRgbRef.current = buf
                setLiveRgb(buf)
              }
              liveRgbRef.current.set(bytes.subarray(11, 11 + expectedLen))
              framesSinceTick++
            }
          }
          return
        }

        if (typeof ev.data === 'string') {
          try {
            const msg = JSON.parse(ev.data) as { method?: string; params?: RuntimeEvent }
            if (msg.method === 'event' && msg.params) {
              const evt = msg.params
              if (evt.event === 'telemetryUpdated') {
                setTelemetry(evt.telemetry)
              } else if (
                evt.event === 'sceneChanged' ||
                evt.event === 'layerExpired' ||
                evt.event === 'cueCompleted'
              ) {
                void refreshScene()
              }
            }
          } catch {
            /* ignore malformed event */
          }
        }
      }

      ws.onclose = () => {
        if (disposed) return
        setWsStatus('disconnected')
        reconnectTimer = window.setTimeout(connect, 1200)
      }
      ws.onerror = () => {
        ws?.close()
      }
    }

    connect()
    return () => {
      disposed = true
      window.clearInterval(fpsTimer)
      window.clearTimeout(reconnectTimer)
      ws?.close()
    }
  }, [activeDeviceId, refreshScene])

  return {
    wsStatus,
    previewFps,
    telemetry,
    scene,
    uv,
    error,
    liveRgb,
    refreshScene,
  }
}

export function fetchMediaLibrary(): Promise<MediaLibraryResponse> {
  return reqJson('/v2/media/library')
}

export function uploadMediaFile(
  file: File,
  opts?: {
    deviceId?: string
    autoPlay?: boolean
    projection?: ProjectionMode
    onProgress?: (pct: number) => void
  },
): Promise<{ item: MediaItem; playback: MediaPlaybackState }> {
  const fd = new FormData()
  fd.append('file', file)
  const qs = new URLSearchParams()
  if (opts?.deviceId) qs.set('deviceId', opts.deviceId)
  if (opts?.autoPlay !== undefined) qs.set('autoPlay', String(opts.autoPlay))
  if (opts?.projection) qs.set('projection', opts.projection)
  const q = qs.toString()
  const url = `${API_BASE}/v2/media/library/upload${q ? `?${q}` : ''}`

  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest()
    xhr.open('POST', url)
    xhr.upload.onprogress = (ev) => {
      if (ev.lengthComputable && opts?.onProgress) {
        opts.onProgress(Math.round((ev.loaded / ev.total) * 100))
      }
    }
    xhr.onload = () => {
      if (xhr.status >= 200 && xhr.status < 300) {
        try {
          resolve(JSON.parse(xhr.responseText) as { item: MediaItem; playback: MediaPlaybackState })
        } catch (err) {
          reject(err)
        }
      } else {
        let msg = xhr.responseText || `HTTP ${xhr.status}`
        try {
          const body = JSON.parse(xhr.responseText) as { error?: string }
          if (body.error) msg = body.error
        } catch {
          /* ignore */
        }
        reject(new Error(msg))
      }
    }
    xhr.onerror = () => reject(new Error('Network error during upload'))
    xhr.send(fd)
  })
}

export function playYoutubeUrl(body: {
  url: string
  deviceId?: string
  projection?: ProjectionMode
  scale?: number
  yawDeg?: number
  pitchDeg?: number
  ambientFill?: boolean
  mirror?: boolean
  gamma?: number
  brightness?: number
  saturation?: number
}): Promise<MediaPlaybackState> {
  return reqJson('/v2/media/youtube', {
    method: 'POST',
    body: JSON.stringify(body),
  })
}

export function playMediaItem(body: {
  itemId: string
  deviceId?: string
  projection?: ProjectionMode
  scale?: number
  yawDeg?: number
  pitchDeg?: number
  ambientFill?: boolean
  mirror?: boolean
  gamma?: number
  brightness?: number
  saturation?: number
}): Promise<MediaPlaybackState> {
  return reqJson('/v2/media/play', {
    method: 'POST',
    body: JSON.stringify(body),
  })
}

export function patchMediaProjection(body: {
  deviceId?: string
  projection?: ProjectionMode
  scale?: number
  yawDeg?: number
  pitchDeg?: number
  ambientFill?: boolean
  mirror?: boolean
  gamma?: number
  brightness?: number
  saturation?: number
}): Promise<MediaPlaybackState> {
  return reqJson('/v2/media/projection', {
    method: 'PATCH',
    body: JSON.stringify(body),
  })
}

export function stopMediaPlayback(deviceId?: string): Promise<MediaPlaybackState> {
  return reqJson('/v2/media/stop', {
    method: 'POST',
    body: JSON.stringify(deviceId ? { deviceId } : {}),
  })
}

export function deleteMediaItem(itemId: string): Promise<{ ok: boolean }> {
  return reqJson(`/v2/media/library/${encodeURIComponent(itemId)}`, {
    method: 'DELETE',
  })
}

export function mediaThumbUrl(itemId: string): string {
  return `${API_BASE}/v2/media/library/${encodeURIComponent(itemId)}/thumb`
}

export function mediaAudioUrl(): string {
  return `${API_BASE}/v2/media/player/audio`
}
