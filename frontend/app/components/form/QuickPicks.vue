<script setup lang="ts">
import type { QuickPick } from "~/composables/useQuickPicks";

defineProps<{
    /** Libellé mono devant les puces (« Récemment », « Par exemple »). */
    label: string;
    items: QuickPick[];
    clearable?: boolean;
}>();

const emit = defineEmits<{
    pick: [QuickPick];
    clear: [];
}>();
</script>

<template>
    <ul v-if="items.length" class="chips" :aria-label="label">
        <li class="lbl-l" aria-hidden="true">{{ label }}</li>
        <li v-for="it in items" :key="`${it.type}|${it.id}`">
            <button type="button" class="chip" @click="emit('pick', it)">
                {{ it.label }}
            </button>
        </li>
        <li v-if="clearable">
            <button
                type="button"
                class="textbtn"
                aria-label="Effacer les recherches récentes"
                @click="emit('clear')"
            >
                Effacer
            </button>
        </li>
    </ul>
</template>
