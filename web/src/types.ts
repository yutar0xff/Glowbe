export type CompiledLayoutSummary = {
  layoutId: string
  displayName?: string
  ledCount: number
  variant?: string
  sourceKind?: 'preset' | 'user'
  dataLineCount?: number
  gpios?: number[]
  layoutHash?: number
  editable?: boolean
  inUseByDevices?: string[]
}

export type LayoutUvLed = {
  i: number
  u: number
  v: number
  channel?: number
  chainIndex?: number
}

export type LayoutUvResponse = {
  layoutId: string
  ledCount: number
  leds: LayoutUvLed[]
}
