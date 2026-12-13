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
    <LayoutSiteShell>
        <div class="doc">
            <h1>{{ title }}<em>.</em></h1>
            <p class="doc-lead">
                <template v-if="notFound">
                    La page que tu cherches n'existe pas ou a été déplacée.
                </template>
                <template v-else>
                    Quelque chose s'est mal passé de notre côté. Réessaie dans un instant.
                </template>
            </p>
            <p class="err-cta">
                <button type="button" class="btn btn-cta btn-inline" @click="handleHome">
                    Retour à la recherche
                    <UiIcon name="arrow-right" :size="20" />
                </button>
            </p>
            <div class="more-guides">
                <LayoutSiteGuideLinks label="Ou lis un guide" />
            </div>
        </div>
    </LayoutSiteShell>
</template>
