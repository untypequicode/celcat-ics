<script setup lang="ts">
import { FAQ } from "~/utils/faq";
</script>

<template>
  <section class="sec" aria-labelledby="h-faq">
    <h2 id="h-faq">Questions <em>fréquentes</em></h2>
    <div class="faq">
      <details v-for="item in FAQ" :key="item.question">
        <summary>{{ item.question }}</summary>
        <p>{{ item.answer }}</p>
      </details>
    </div>
  </section>
</template>
