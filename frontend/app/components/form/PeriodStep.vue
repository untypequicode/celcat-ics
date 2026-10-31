<script setup lang="ts">
const start = defineModel<string>("start", { required: true });
const end = defineModel<string>("end", { required: true });
const rolling = defineModel<boolean>("rolling", { required: true });
const pastDays = defineModel<number>("pastDays", { required: true });
const futureDays = defineModel<number>("futureDays", { required: true });

const pastDaysText = computed({
    get: () => String(pastDays.value),
    set: (v) => (pastDays.value = Number(v)),
});
const futureDaysText = computed({
    get: () => String(futureDays.value),
    set: (v) => (futureDays.value = Number(v)),
});
</script>

<template>
    <div>
        <FormStepHeading :number="2" title="Période" />

        <div class="mb-6 grid grid-cols-2 gap-2 font-mono text-xs uppercase tracking-wide">
            <button
                type="button"
                :class="[
                    'py-3 transition-colors',
                    rolling
                        ? 'bg-ink text-paper dark:bg-paper dark:text-graphite'
                        : 'bg-ink/[0.06] hover:bg-ink/10 dark:bg-paper/[0.08]',
                ]"
                @click="rolling = true"
            >
                Glissante (recommandé)
            </button>
            <button
                type="button"
                :class="[
                    'py-3 transition-colors',
                    !rolling
                        ? 'bg-ink text-paper dark:bg-paper dark:text-graphite'
                        : 'bg-ink/[0.06] hover:bg-ink/10 dark:bg-paper/[0.08]',
                ]"
                @click="rolling = false"
            >
                Dates fixes
            </button>
        </div>

        <div v-if="rolling" class="grid grid-cols-1 gap-4 sm:grid-cols-2 sm:gap-6">
            <FormTextField v-model="pastDaysText" label="Jours passés" type="number" />
            <FormTextField v-model="futureDaysText" label="Jours à venir" type="number" />
            <p class="text-xs leading-relaxed text-mist dark:text-smoke sm:col-span-2">
                La période suit la date du jour : le calendrier auquel tu t'abonnes reste à jour sans
                avoir à regénérer le lien.
            </p>
        </div>
        <div v-else class="grid grid-cols-1 gap-4 sm:grid-cols-2 sm:gap-6">
            <FormTextField v-model="start" label="Début" type="date" />
            <FormTextField v-model="end" label="Fin" type="date" />
            <p class="text-xs leading-relaxed text-mist dark:text-smoke sm:col-span-2">
                Avec des dates fixes, le calendrier cessera de se mettre à jour après la date de fin.
            </p>
        </div>
    </div>
</template>
