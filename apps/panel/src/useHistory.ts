import type { Archive } from './history'
import { computed, onUnmounted, ref, shallowRef, watch } from 'vue'
import { getArchive, getRecent } from './history'

interface Recording {
  recording: boolean
  samples: number
  files: number
}

export function useHistory(log: Recording) {
  const data = shallowRef<Archive>()
  const live = ref(false)
  const following = ref(false)
  const cursor = ref(0)
  const error = ref('')
  const loading = ref(false)
  const rows = computed(() => data.value?.rows ?? [])
  const row = computed(() => rows.value[cursor.value])
  let ticket = 0

  async function request(read: () => Promise<Archive>, at?: number) {
    const token = ++ticket
    loading.value = true
    try {
      const result = await read()
      if (token !== ticket)
        return
      error.value = ''
      data.value = result
      const index = live.value ? result.count - 1 : at ?? result.marks.at(-1) ?? result.count - 1
      cursor.value = Math.max(0, Math.min(result.rows.length - 1, index - result.start))
    }
    catch (e) {
      if (token === ticket)
        error.value = e instanceof Error ? e.message : String(e)
    }
    finally {
      if (token === ticket)
        loading.value = false
    }
  }

  function show(file: string | null = null, at?: number) {
    if (live.value)
      data.value = undefined
    live.value = following.value = false
    return request(() => getArchive(file, at ?? null), at)
  }

  function resume() {
    if (!live.value)
      data.value = undefined
    live.value = following.value = true
    return request(() => getRecent(data.value))
  }

  function select(index: number) {
    if (index < 0 || index >= rows.value.length)
      return
    if (live.value) {
      // Inspecting a peak freezes the viewport, never the recorder.
      following.value = false
      ticket++
      loading.value = false
    }
    cursor.value = index
  }

  function jump(at: number) {
    const page = data.value
    if (!page)
      return
    if (at >= page.start && at < page.start + page.rows.length)
      select(at - page.start)
    else if (page.file)
      void show(page.file, at)
  }

  watch(() => log.recording, (on, was) => {
    if (on) {
      data.value = undefined
      void resume()
    }
    else if (live.value || (!was && log.files)) {
      void show()
    }
  }, { immediate: true })

  watch(() => log.samples, () => {
    if (live.value && following.value && log.recording && !loading.value)
      void resume()
  })

  onUnmounted(() => { ticket++ })
  return { data, error, live, following, loading, cursor, rows, row, select, show, jump, resume }
}
