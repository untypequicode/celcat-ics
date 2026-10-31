<script setup lang="ts">
const props = defineProps<{
  url: string
  copied: boolean
}>()

const emit = defineEmits<{
  copy: []
}>()

type TestResult =
  | { ok: true; courses: number; allDay: number; next: string | null; stale: boolean; ageMinutes: number }
  | { ok: false; message: string }

const testing = ref(false)
const test = ref<TestResult | null>(null)

watch(
  () => props.url,
  () => (test.value = null)
)

function parseIcsDate(raw: string): Date | null {
  const m = raw.match(/^(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2})Z)?$/)
  if (!m) return null
  const [, y, mo, d, h = '0', mi = '0', s = '0'] = m
  return m[4]
    ? new Date(Date.UTC(+y!, +mo! - 1, +d!, +h, +mi, +s))
    : new Date(+y!, +mo! - 1, +d!)
}

async function runTest() {
  testing.value = true
  test.value = null
  try {
    const res = await fetch(props.url)
    const body = await res.text()
    if (!res.ok) {
      test.value = { ok: false, message: body || `Erreur ${res.status}` }
      return
    }
    // Les cours ont une heure (DTSTART:...Z), les vacances sont sur la journée (DTSTART;VALUE=DATE:...).
    const timed = [...body.matchAll(/^DTSTART:(\S+)/gm)].map((m) => parseIcsDate(m[1]!))
    const allDay = (body.match(/^DTSTART;VALUE=DATE:/gm) ?? []).length
    const now = Date.now()
    const upcoming = timed
      .filter((d): d is Date => !!d && d.getTime() > now)
      .sort((a, b) => a.getTime() - b.getTime())[0]
    test.value = {
      ok: true,
      courses: timed.length,
      allDay,
      next: upcoming
        ? upcoming.toLocaleString('fr-FR', { weekday: 'long', day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' })
        : null,
      stale: res.headers.get('x-cache') === 'STALE',
      ageMinutes: Math.round(Number(res.headers.get('x-data-age') ?? 0) / 60),
    }
  } catch {
    test.value = { ok: false, message: 'Le serveur est injoignable.' }
  } finally {
    testing.value = false
  }
}
</script>

<template>
  <div class="bg-ink/[0.03] p-6 dark:bg-paper/[0.04] sm:p-8">
    <p class="mb-6 font-mono text-[11px] uppercase tracking-[0.3em] text-mist dark:text-smoke">
      Résultat
    </p>

    <div v-if="!props.url" class="py-10 text-center text-sm text-mist dark:text-smoke">
      Le lien apparaîtra ici.
    </div>

    <div v-else class="space-y-5">
      <div class="break-all bg-ink px-4 py-3 font-mono text-[11px] leading-relaxed text-paper dark:bg-paper dark:text-graphite">
        {{ props.url }}
      </div>

      <div class="grid grid-cols-3 gap-2">
        <button
          type="button"
          class="bg-signal py-3 font-mono text-xs uppercase tracking-wide text-paper transition-opacity hover:opacity-90"
          @click="emit('copy')"
        >
          {{ copied ? 'Copié ✓' : 'Copier' }}
        </button>
        <button
          type="button"
          :disabled="testing"
          class="bg-ink/[0.06] py-3 font-mono text-xs uppercase tracking-wide transition-colors hover:bg-ink/10 disabled:opacity-50 dark:bg-paper/[0.08] dark:hover:bg-paper/[0.14]"
          @click="runTest"
        >
          {{ testing ? 'Test…' : 'Tester' }}
        </button>
        <a
          :href="props.url"
          target="_blank"
          rel="noopener"
          class="flex items-center justify-center bg-ink/[0.06] py-3 text-center font-mono text-xs uppercase tracking-wide transition-colors hover:bg-ink/10 dark:bg-paper/[0.08] dark:hover:bg-paper/[0.14]"
        >
          Ouvrir
        </a>
      </div>

      <div
        v-if="test"
        role="status"
        :class="[
          'border-l-[3px] px-4 py-3 text-xs leading-relaxed',
          test.ok && test.courses > 0 ? 'border-emerald-500' : 'border-signal',
          'bg-ink/[0.03] dark:bg-paper/[0.05]',
        ]"
      >
        <template v-if="test.ok">
          <p v-if="test.courses > 0">
            <strong>{{ test.courses }} cours</strong> trouvés sur la période<span v-if="test.allDay">
              (+ {{ test.allDay }} journée{{ test.allDay > 1 ? 's' : '' }} de vacances ou d'événement)</span
            >.
          </p>
          <p v-else class="text-signal">
            Aucun cours sur cette période. Vérifie l'identifiant : Celcat ne signale pas les
            ressources inconnues.
          </p>
          <p v-if="test.next" class="mt-1 text-mist dark:text-smoke">Prochain cours : {{ test.next }}</p>
          <p v-if="test.stale" class="mt-1 text-signal">
            Celcat ne répond pas : données de secours datant d'environ {{ test.ageMinutes }} min.
          </p>
        </template>
        <p v-else class="text-signal">{{ test.message }}</p>
      </div>
    </div>
  </div>
</template>
