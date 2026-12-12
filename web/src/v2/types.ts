export type DeviceKind = 'esp32' | 'virtual'
export type PixelFormat = 'rgb888' | 'rgb565'
export type BlendMode = 'normal' | 'add' | 'screen' | 'multiply' | 'alphaMask'
export type DisconnectPolicy = 'keep' | 'remove'

export type TelemetrySnapshot = {
  fpsOut: number
  fpsRx?: number
  rttMs?: number
  espRssi?: number
  espDrops?: number
  espFrameAborts?: number
  espQueueDrops?: number
  espFramesComplete?: number
  espAddr?: string
  espLayoutHash?: number
  layoutMismatch: boolean
  framesSent: number
  capsMask?: number
  fwVersion?: string
  batteryMv?: number
  tempC?: number
}

export type DeviceListEntry = {
  id: string
  displayName: string
  kind: DeviceKind
  deviceUid?: string
  espIp?: string
  mdnsHostname?: string
  layoutId: string
  outputFps: number
  pixelFormat: PixelFormat
  lowLatency: boolean
  masterBrightness: number
  frontYawDeg: number
  ledGamma: number
  colorBalance: [number, number, number]
  isDefault: boolean
  ledCount: number
  angularPitchDeg: number
  visibleMinElDeg: number
  visibleMaxElDeg: number
  telemetry: TelemetrySnapshot
}

export type DiscoveredV2Device = {
  deviceUid: string
  ip: string
  layoutId: string
  layoutHash: number
  ledCount: number
  maxFps: number
  capsMask: number
  fwVersion: string
  lastSeenMsAgo: number
  registeredDeviceId?: string
}

export type DeviceListResponse = {
  defaultDeviceId: string
  devices: DeviceListEntry[]
  discovered: DiscoveredV2Device[]
}

export type ShaderPreset = {
  id: string
  displayName: string
  description: string
  code: string
  defaultParams: number[]
}

export type CatalogResponse = {
  emotions: string[]
  palettes: string[]
  agentStates: string[]
  themes: string[]
  shaderPresets: ShaderPreset[]
  blendModes: BlendMode[]
  layerSources: string[]
  audioPatterns: string[]
  audioPalettes: string[]
}

export type SphereTransform = {
  yawDeg?: number
  pitchDeg?: number
  rollDeg?: number
  scale?: number
}

export type SignalBinding = {
  target: string
  signal: string
  inMin?: number
  inMax?: number
  outMin?: number
  outMax?: number
  clamp?: boolean
}

export type LayerSummary = {
  id: string
  z: number
  owner: string
  enabled: boolean
  opacity: number
  blend: BlendMode
  transform: SphereTransform
  sourceKind: string
  ttlRemainingMs?: number
  onDisconnect: DisconnectPolicy
  source: Record<string, unknown>
  bindings: SignalBinding[]
}

export type SceneSnapshot = {
  device: DeviceListEntry
  ledCount: number
  angularPitchDeg: number
  visibleMinElDeg: number
  visibleMaxElDeg: number
  activeCues: number
  layers: LayerSummary[]
  telemetry: TelemetrySnapshot
  uptimeSec: number
}

export type RuntimeEvent =
  | { event: 'sceneChanged'; deviceId: string; layerCount: number }
  | { event: 'layerExpired'; deviceId: string; layerId: string }
  | { event: 'cueCompleted'; deviceId: string; cueId: string }
  | { event: 'telemetryUpdated'; deviceId: string; telemetry: TelemetrySnapshot }
  | { event: 'deviceInput'; deviceId: string; sensor: string; payload: Record<string, unknown> }

export type AudioInputInfo = {
  id: string
  name: string
  isDefault: boolean
}

export type AudioInputsResponse = {
  platform: string
  inputs: AudioInputInfo[]
  selectedInputId: string | null
}

export type AudioSnapshot = {
  connected: boolean
  level: number
  peak: number
  bands: number[]
}

export type ProjectionMode = 'window' | 'wrap' | 'dome' | 'equirect'
export type MediaItemKind = 'image' | 'video' | 'youtube'
export type MediaPlaybackPhase =
  | 'idle'
  | 'resolving'
  | 'extractingThumb'
  | 'buffering'
  | 'playing'
  | 'error'

export type ProjectionSettings = {
  projection: ProjectionMode
  scale: number
  yawDeg: number
  pitchDeg: number
  ambientFill: boolean
  mirror: boolean
  gamma: number
  brightness: number
  saturation: number
}

export type MediaItem = {
  id: string
  kind: MediaItemKind
  title: string
  createdAtMs: number
  fileRel?: string
  youtubeUrl?: string
  thumbRel?: string
  width: number
  height: number
  defaultProjection: ProjectionSettings
}

export type MediaPlaybackState = {
  playing: boolean
  phase: MediaPlaybackPhase
  statusMessage?: string
  framesRendered: number
  itemId?: string
  title?: string
  kind?: MediaItemKind
  audioAvailable: boolean
  projection: ProjectionSettings
  targetDeviceId?: string
  error?: string
}

export type MediaLibraryResponse = {
  items: MediaItem[]
  playback: MediaPlaybackState
}
