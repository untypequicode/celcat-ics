<script setup lang="ts">
import { GUIDE_PAGES, HOME_PAGE, type SitePage } from "#shared/utils/pages";

const props = defineProps<{
    /** Page décrite (chemin, titre, description). */
    page: SitePage;
    /** H1 affiché. */
    heading: string;
    /** Phrase d'introduction. */
    intro: string;
    faq?: { question: string; answer: string }[];
}>();

useSiteSeo({
    path: props.page.path,
    title: props.page.title,
    description: props.page.description,
    dateModified: props.page.lastmod,
    breadcrumbs: [
        { name: HOME_PAGE.label, path: HOME_PAGE.path },
        { name: props.page.label, path: props.page.path },
    ],
    faq: props.faq,
});

const others = GUIDE_PAGES.filter((guide) => guide.path !== props.page.path);
</script>

<template>
    <div class="min-h-screen font-sans">
        <LayoutDisclaimerBar />

        <div class="mx-auto max-w-3xl px-6 pt-10 sm:px-10 sm:pt-16">
            <div class="mb-10 flex items-center justify-between gap-4 sm:mb-16">
                <nav aria-label="Fil d'Ariane">
                    <ol
                        class="flex flex-wrap items-center gap-x-2 font-mono text-[11px] uppercase tracking-[0.25em] text-mist dark:text-smoke"
                    >
                        <li>
                            <NuxtLink to="/" class="underline-offset-4 hover:underline"
                                >Celcat &rarr; ICS</NuxtLink
                            >
                        </li>
                        <li aria-hidden="true">/</li>
                        <li aria-current="page">{{ page.label }}</li>
                    </ol>
                </nav>
                <ThemeToggle />
            </div>

            <main>
                <p
                    class="mb-4 font-mono text-[11px] uppercase tracking-[0.3em] text-mist dark:text-smoke"
                >
                    Guide
                </p>
                <h1 class="font-serif text-4xl leading-[1.05] tracking-tight sm:text-6xl">
                    {{ heading }}
                </h1>
                <p class="mt-6 text-base leading-relaxed text-mist dark:text-smoke sm:text-lg">
                    {{ intro }}
                </p>

                <div class="guide-content mt-12 space-y-10">
                    <slot />
                </div>

                <section class="mt-16 border-t-[3px] border-signal pt-6">
                    <h2 class="font-serif text-2xl sm:text-3xl">
                        Pas encore de lien d'abonnement ?
                    </h2>
                    <p class="mt-3 text-sm leading-relaxed text-mist dark:text-smoke sm:text-base">
                        Génère-le en quelques secondes depuis ton Celcat, puis reviens ici
                        pour l'ajouter à ton agenda.
                    </p>
                    <NuxtLink
                        to="/"
                        class="mt-6 inline-block bg-ink px-8 py-4 text-center font-mono text-xs uppercase tracking-[0.2em] text-paper transition-colors hover:bg-signal dark:bg-paper dark:text-graphite dark:hover:bg-signal dark:hover:text-paper"
                    >
                        Générer mon lien &rarr;
                    </NuxtLink>
                </section>

                <LayoutSiteGuideLinks :current="page.path" label="Autres guides" class="mt-12" />
            </main>
        </div>

        <LayoutSiteFooter />
    </div>
</template>

<style scoped>
.guide-content :deep(h2) {
    font-family: theme("fontFamily.serif");
    font-size: 1.5rem;
    line-height: 1.2;
    margin-bottom: 1rem;
}
.guide-content :deep(p),
.guide-content :deep(li) {
    font-size: 0.95rem;
    line-height: 1.7;
    color: theme("colors.mist");
}
.guide-content :deep(ol) {
    list-style: decimal;
    padding-left: 1.25rem;
}
.guide-content :deep(ul) {
    list-style: disc;
    padding-left: 1.25rem;
}
.guide-content :deep(li + li) {
    margin-top: 0.5rem;
}
.guide-content :deep(p + p),
.guide-content :deep(p + ol),
.guide-content :deep(p + ul) {
    margin-top: 0.75rem;
}
.guide-content :deep(a) {
    color: theme("colors.ink");
    text-decoration: underline;
    text-decoration-color: theme("colors.signal");
    text-decoration-thickness: 2px;
    text-underline-offset: 4px;
}
.guide-content :deep(strong) {
    color: theme("colors.ink");
}
:global(.dark) .guide-content :deep(p),
:global(.dark) .guide-content :deep(li) {
    color: theme("colors.smoke");
}
:global(.dark) .guide-content :deep(a),
:global(.dark) .guide-content :deep(strong) {
    color: theme("colors.paper");
}
.guide-content :deep(code) {
    font-family: theme("fontFamily.mono");
    font-size: 0.85em;
}
</style>
