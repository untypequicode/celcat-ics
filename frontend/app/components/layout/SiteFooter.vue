<script setup lang="ts">
import { REPO_URL } from "~/composables/useSiteSeo";
</script>

<template>
  <footer class="foot">
    <div class="page foot-in">
      <p>
        Projet étudiant non officiel, sans lien avec l'université ni avec l'éditeur de
        Celcat. Vérifie toujours tes examens sur la source officielle.
      </p>
      <ul>
        <li>
          <a :href="REPO_URL" target="_blank" rel="noopener">
            Code source sur GitHub
            <UiIcon name="external" :size="16" />
          </a>
        </li>
        <li>
          <a :href="`${REPO_URL}/issues`" target="_blank" rel="noopener">
            Signaler un problème
            <UiIcon name="external" :size="16" />
          </a>
        </li>
      </ul>
    </div>
  </footer>
</template>
