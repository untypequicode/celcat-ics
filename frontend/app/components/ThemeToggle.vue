<script setup lang="ts">
const { scheme, toggle } = useColorScheme();

// Le thème réel est connu côté client uniquement : on évite tout écart
// d'hydratation en n'exposant l'état « actif » qu'après le montage.
const mounted = ref(false);
onMounted(() => (mounted.value = true));
</script>

<template>
  <button
    type="button"
    class="theme-btn"
    aria-label="Thème sombre"
    :aria-pressed="mounted && scheme === 'dark' ? 'true' : 'false'"
    title="Basculer entre le thème clair et le thème sombre"
    @click="toggle"
  >
    <UiIcon name="contrast" :size="20" />
  </button>
</template>
