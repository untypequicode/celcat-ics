<script setup lang="ts">
import { GUIDE_PAGES } from "#shared/utils/pages";

defineProps<{
  /** Chemin de la page courante, exclu de la liste. */
  current?: string;
  /** Libellé introductif. */
  label?: string;
  /** Affiche aussi la description de chaque guide. */
  detailed?: boolean;
}>();
</script>

<template>
  <nav aria-label="Guides">
    <p v-if="label" class="glabel">{{ label }}</p>
    <ul v-if="detailed" class="guides-list">
      <li v-for="page in GUIDE_PAGES.filter((g) => g.path !== current)" :key="page.path">
        <NuxtLink :to="page.path">
          <span>
            <span class="g-t">{{ page.label }}</span>
            <span class="g-d">{{ page.description }}</span>
          </span>
          <UiIcon name="arrow-right" :size="20" />
        </NuxtLink>
      </li>
    </ul>
    <ul v-else class="glinks">
      <li v-for="page in GUIDE_PAGES.filter((g) => g.path !== current)" :key="page.path">
        <NuxtLink :to="page.path">{{ page.label }}</NuxtLink>
      </li>
    </ul>
  </nav>
</template>
