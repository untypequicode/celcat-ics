<script setup lang="ts">
import { FAQ } from "~/utils/faq";

const STEPS = [
    {
        title: "Trouve ta ressource",
        text: "Recherche ton groupe, ta salle ou ta matière par son nom, ou colle un lien copié depuis ton Celcat.",
    },
    {
        title: "Choisis la période",
        text: "Une période glissante suit la date du jour : ton calendrier reste à jour toute l'année sans regénérer le lien.",
    },
    {
        title: "Abonne-toi",
        text: "Ajoute le lien dans Google Agenda, Apple Calendar ou Outlook. Les changements de salle ou d'horaire apparaissent automatiquement.",
    },
];
</script>

<template>
    <section
        aria-labelledby="guide-title"
        class="mx-auto max-w-6xl px-6 pt-20 sm:px-10 sm:pt-32"
    >
        <p
            class="mb-4 font-mono text-[11px] uppercase tracking-[0.3em] text-mist dark:text-smoke"
        >
            Mode d'emploi
        </p>
        <h2 id="guide-title" class="mb-12 max-w-3xl font-serif text-3xl sm:text-5xl">
            Ton emploi du temps Celcat dans ton agenda, en trois étapes
        </h2>
        <ol class="grid grid-cols-1 gap-8 sm:grid-cols-3 sm:gap-10">
            <li
                v-for="(step, index) in STEPS"
                :key="step.title"
                class="border-t-[3px] border-signal pt-5"
            >
                <span class="font-serif text-4xl italic text-signal">{{
                    String(index + 1).padStart(2, "0")
                }}</span>
                <h3 class="mt-2 font-serif text-xl sm:text-2xl">{{ step.title }}</h3>
                <p class="mt-3 text-sm leading-relaxed text-mist dark:text-smoke">
                    {{ step.text }}
                </p>
            </li>
        </ol>
        <LayoutSiteGuideLinks class="mt-10" label="Guides détaillés" />
    </section>

    <section
        aria-labelledby="faq-title"
        class="mx-auto max-w-6xl px-6 pt-20 sm:px-10 sm:pt-32"
    >
        <p
            class="mb-4 font-mono text-[11px] uppercase tracking-[0.3em] text-mist dark:text-smoke"
        >
            FAQ
        </p>
        <h2 id="faq-title" class="mb-10 font-serif text-3xl sm:text-5xl">
            Questions fréquentes
        </h2>
        <div class="divide-y divide-ink/10 border-y border-ink/10 dark:divide-paper/10 dark:border-paper/10">
            <details v-for="item in FAQ" :key="item.question" class="group py-5">
                <summary
                    class="flex cursor-pointer list-none items-start justify-between gap-6 font-serif text-lg sm:text-xl [&::-webkit-details-marker]:hidden"
                >
                    <h3>{{ item.question }}</h3>
                    <span
                        aria-hidden="true"
                        class="font-mono text-xl leading-none text-mist transition-transform group-open:rotate-45 dark:text-smoke"
                        >+</span
                    >
                </summary>
                <p class="mt-4 max-w-3xl text-sm leading-relaxed text-mist dark:text-smoke sm:text-base">
                    {{ item.answer }}
                </p>
            </details>
        </div>
    </section>
</template>
