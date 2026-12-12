export const API_BASE = import.meta.env.VITE_GLOWBE_API_BASE ?? ''
export const DEVICE_URL_PARAM = 'device'
export const LAST_DEVICE_STORAGE_KEY = 'glowbe.lastDeviceId.v2'

/** Human-readable message for fetch/AbortController failures. */
export function formatRuntimeError(err: unknown): string {
  if (err instanceof DOMException && err.name === 'AbortError') {
    return 'Timed out waiting for the runtime. It may be busy or unreachable — retry in a moment.'
  }
  if (err instanceof Error) {
    const msg = err.message.trim()
    if (!msg || /aborted without reason/i.test(msg) || msg === 'The user aborted a request.') {
      return 'Timed out waiting for the runtime. It may be busy or unreachable — retry in a moment.'
    }
    return msg
  }
  return String(err)
}

export function readActiveDeviceFromUrl(): string | null {
  const id = new URLSearchParams(location.search).get(DEVICE_URL_PARAM)
  return id && id.trim() ? id.trim() : null
}

export function readRememberedDeviceId(): string | null {
  try {
    const saved = localStorage.getItem(LAST_DEVICE_STORAGE_KEY)
    return saved && saved.trim() ? saved.trim() : null
  } catch {
    return null
  }
}

export function writeRememberedDeviceId(deviceId: string | null) {
  try {
    if (deviceId && deviceId.trim()) {
      localStorage.setItem(LAST_DEVICE_STORAGE_KEY, deviceId.trim())
    }
  } catch {
    /* ignore storage errors */
  }
}

export function readInitialActiveDeviceId(): string | null {
  return readActiveDeviceFromUrl() ?? readRememberedDeviceId()
}

export function writeActiveDeviceToUrl(deviceId: string | null) {
  const u = new URL(location.href)
  if (deviceId) {
    u.searchParams.set(DEVICE_URL_PARAM, deviceId)
  } else {
    u.searchParams.delete(DEVICE_URL_PARAM)
  }
  history.replaceState(null, '', `${u.pathname}${u.search}${u.hash}`)
  writeRememberedDeviceId(deviceId)
}

export function resolveGlowbeWsUrl(
  deviceId?: string | null,
  pathname = '/v2/ws',
): string {
  const base = import.meta.env.VITE_GLOWBE_API_BASE ?? ''
  let url: URL
  if (!base) {
    const p = location.protocol === 'https:' ? 'wss:' : 'ws:'
    url = new URL(`${p}//${location.host}${pathname}`)
  } else {
    const u = new URL(base.startsWith('http') ? base : `http://${base}`)
    u.protocol = u.protocol === 'https:' ? 'wss:' : 'ws:'
    u.pathname = pathname
    u.search = ''
    u.hash = ''
    url = u
  }
  if (deviceId) {
    url.searchParams.set('deviceId', deviceId)
  }
  return url.toString()
}
