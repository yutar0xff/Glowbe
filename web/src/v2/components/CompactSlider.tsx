import { Slider } from '@/components/ui/slider'
import { cn } from '@/lib/utils'

export function CompactSlider({
  label,
  value,
  min,
  max,
  step = 1,
  unit = '',
  decimals = 0,
  disabled,
  onChange,
  onCommit,
  className,
}: {
  label: string
  value: number
  min: number
  max: number
  step?: number
  unit?: string
  decimals?: number
  disabled?: boolean
  onChange: (value: number) => void
  onCommit?: (value: number) => void
  className?: string
}) {
  const formatted = decimals > 0 ? value.toFixed(decimals) : Math.round(value).toString()

  return (
    <div className={cn('space-y-1.5', className)}>
      <div className="flex items-center justify-between gap-2 text-xs">
        <span className="min-w-0 truncate font-medium text-muted-foreground">{label}</span>
        <span className="shrink-0 font-mono text-[11px] tabular-nums text-foreground">
          {formatted}
          {unit}
        </span>
      </div>
      <Slider
        min={min}
        max={max}
        step={step}
        value={[value]}
        disabled={disabled}
        onValueChange={(vals) => {
          const next = vals[0]
          if (next !== undefined) onChange(next)
        }}
        onValueCommit={(vals) => {
          const next = vals[0]
          if (next !== undefined && onCommit) onCommit(next)
        }}
        aria-label={label}
      />
    </div>
  )
}
