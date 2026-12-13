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
</script>

<template>
    <div class="doc">
        <nav aria-label="Fil d'Ariane">
            <ol class="crumbs">
                <li>
                    <NuxtLink to="/">Celcat → ICS</NuxtLink>
                    <UiIcon name="chevron-right" :size="14" />
                </li>
                <li aria-current="page">{{ page.label }}</li>
            </ol>
        </nav>

        <h1>{{ heading }}</h1>
        <p class="doc-lead">{{ intro }}</p>

        <div class="prose-guide">
            <slot />
        </div>

        <section class="doc-cta" aria-labelledby="cta-h">
            <h2 id="cta-h">Pas encore de lien d'abonnement ?</h2>
            <p>
                Cherche ton groupe en quelques secondes, vois ta semaine, puis reviens ici
                si tu as besoin d'aide pour l'ajouter à ton agenda.
            </p>
            <NuxtLink to="/" class="btn btn-cta">
                Générer mon lien
                <UiIcon name="arrow-right" :size="20" />
            </NuxtLink>
        </section>

        <div class="more-guides">
            <LayoutSiteGuideLinks :current="page.path" label="Autres guides" />
        </div>
    </div>
</template>
