<script setup lang="ts">
import type { NuxtError } from "#app";

const props = defineProps<{ error: NuxtError }>();

const notFound = computed(() => props.error.statusCode === 404);
const title = computed(() =>
    notFound.value ? "Page introuvable" : "Une erreur est survenue",
);

useHead({ title: computed(() => `${title.value} — Celcat → ICS`) });
useSeoMeta({
    robots: "noindex, nofollow",
    description: "Cette page n'existe pas ou a été déplacée.",
});

const handleHome = () => clearError({ redirect: "/" });
</script>

<template>
    <div class="min-h-screen font-sans">
        <LayoutDisclaimerBar />
        <div class="mx-auto max-w-3xl px-6 py-16 sm:px-10 sm:py-28">
            <div class="mb-12 flex items-center justify-between gap-4">
                <p
                    class="font-mono text-[11px] uppercase tracking-[0.3em] text-mist dark:text-smoke"
                >
                    Erreur {{ error.statusCode }}
                </p>
                <ThemeToggle />
            </div>
            <main>
                <h1 class="font-serif text-5xl leading-[0.95] tracking-tight sm:text-7xl">
                    {{ title }}<span class="italic text-signal">.</span>
                </h1>
                <p class="mt-6 max-w-xl text-base leading-relaxed text-mist dark:text-smoke sm:text-lg">
                    <template v-if="notFound">
                        La page que tu cherches n'existe pas ou a été déplacée.
                    </template>
                    <template v-else>
                        Quelque chose s'est mal passé de notre côté. Réessaie dans un instant.
                    </template>
                </p>
                <button
                    type="button"
                    class="mt-10 bg-ink px-8 py-4 text-center font-mono text-xs uppercase tracking-[0.2em] text-paper transition-colors hover:bg-signal dark:bg-paper dark:text-graphite dark:hover:bg-signal dark:hover:text-paper"
                    @click="handleHome"
                >
                    Retour au générateur &rarr;
                </button>
                <LayoutSiteGuideLinks class="mt-14" />
            </main>
        </div>
    </div>
</template>
