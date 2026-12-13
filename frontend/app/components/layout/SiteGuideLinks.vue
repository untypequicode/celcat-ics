<script setup lang="ts">
import { GUIDE_PAGES } from "#shared/utils/pages";

defineProps<{
    /** Chemin de la page courante, exclu de la liste. */
    current?: string;
    /** Libellé introductif. */
    label?: string;
}>();
</script>

<template>
    <nav aria-label="Guides" class="font-mono text-xs uppercase tracking-wide">
        <span class="text-mist dark:text-smoke">{{ label ?? "Guides" }} :</span>
        <template v-for="page in GUIDE_PAGES" :key="page.path">
            <template v-if="page.path !== current">
                <span aria-hidden="true" class="mx-2 text-mist dark:text-smoke">&middot;</span>
                <NuxtLink
                    :to="page.path"
                    class="underline decoration-signal decoration-2 underline-offset-4 transition-opacity hover:opacity-80"
                    >{{ page.label }}</NuxtLink
                >
            </template>
        </template>
    </nav>
</template>
