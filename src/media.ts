export type Attachment = {
  kind: 'image' | 'video'
  name: string
  preview: string
  frames: string[]
  duration: number
}

export const MAX_IMAGE_BYTES = 8 * 1024 * 1024
export const MAX_VIDEO_BYTES = 100 * 1024 * 1024
export const VIDEO_FRAMES = 6
export const VIDEO_TIMEOUT = 15_000
const FRAME_SIDE = 768
const FRAME_QUALITY = 0.72

const imageTypes = ['image/png', 'image/jpeg']
const videoName = /\.(?:mp4|m4v|webm|mov|ogv|ogg)$/i

export function mediaKind(file: File): Attachment['kind'] | null {
  if (imageTypes.includes(file.type)) return 'image'
  if (file.type.startsWith('video/') || videoName.test(file.name)) return 'video'
  return null
}

export function readImage(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result))
    reader.onerror = () => reject(reader.error ?? new Error('image'))
    reader.readAsDataURL(file)
  })
}

function once(video: HTMLVideoElement, event: string, timeout: number) {
  return new Promise<void>((resolve, reject) => {
    const done = () => {
      finish()
      resolve()
    }
    const fail = () => {
      finish()
      reject(new Error('video'))
    }
    const timer = setTimeout(fail, timeout)
    function finish() {
      clearTimeout(timer)
      video.removeEventListener(event, done)
      video.removeEventListener('error', fail)
    }
    video.addEventListener(event, done, { once: true })
    video.addEventListener('error', fail, { once: true })
  })
}

export async function readVideo(file: File, timeout = VIDEO_TIMEOUT): Promise<{ frames: string[]; duration: number }> {
  const url = URL.createObjectURL(file)
  const video = document.createElement('video')
  video.muted = true
  video.playsInline = true
  video.preload = 'auto'
  const deadline = Date.now() + timeout
  const remaining = () => Math.max(1, deadline - Date.now())
  try {
    const loaded = once(video, 'loadeddata', remaining())
    video.src = url
    await loaded
    const width = video.videoWidth
    const height = video.videoHeight
    if (!width || !height) throw new Error('video')
    const duration = Number.isFinite(video.duration) && video.duration > 0 ? video.duration : 0
    const scale = Math.min(1, FRAME_SIDE / Math.max(width, height))
    const canvas = document.createElement('canvas')
    canvas.width = Math.max(1, Math.round(width * scale))
    canvas.height = Math.max(1, Math.round(height * scale))
    const context = canvas.getContext('2d')
    if (!context) throw new Error('canvas')
    const count = duration ? Math.max(1, Math.min(VIDEO_FRAMES, Math.ceil(duration))) : 1
    const frames: string[] = []
    for (let index = 0; index < count; index++) {
      if (duration) {
        const time = Math.min(duration * ((index + 0.5) / count), Math.max(0, duration - 0.05))
        const seeked = once(video, 'seeked', remaining())
        video.currentTime = time
        await seeked
      }
      context.drawImage(video, 0, 0, canvas.width, canvas.height)
      frames.push(canvas.toDataURL('image/jpeg', FRAME_QUALITY))
    }
    return { frames, duration }
  } finally {
    video.removeAttribute('src')
    video.load()
    URL.revokeObjectURL(url)
  }
}

export function formatDuration(seconds: number) {
  if (!Number.isFinite(seconds) || seconds <= 0) return ''
  const total = Math.round(seconds)
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`
}
