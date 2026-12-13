<script setup lang="ts">
const STEPS = [
  {
    title: "Cherche ton groupe.",
    text: "Tape quelques lettres de son nom, puis choisis-le dans la liste. Une salle ou une matière marche aussi.",
  },
  {
    title: "Regarde ta semaine.",
    text: "L'aperçu montre tes cours tels que Celcat les donne. Garde la période glissante : elle suit la date du jour, sans regénérer le lien.",
  },
  {
    title: "Ajoute-le à ton agenda.",
    text: "Un appui sur le gros bouton ouvre ton application. Sinon, copie le lien et colle-le dans « À partir de l'URL ».",
  },
];
</script>

<template>
  <section class="sec" aria-labelledby="h-how">
    <h2 id="h-how">Mode d'emploi en <em>trois étapes</em></h2>
    <ol class="how">
      <li v-for="(step, i) in STEPS" :key="step.title">
        <span class="num" aria-hidden="true">{{ i + 1 }}</span>
        <b>{{ step.title }}</b>
        <span class="d">{{ step.text }}</span>
      </li>
    </ol>
  </section>
</template>
