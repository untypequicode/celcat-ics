<script setup lang="ts">
import { DEFAULT_COLORS, NEW_ROW_COLOR } from "~/utils/defaultColors";

const enabled = defineModel<boolean>("enabled", { required: true });
const colors = defineModel<{ type: string; color: string }[]>("colors", { required: true });

// Modifier une couleur signifie qu'on veut l'appliquer dans l'agenda.
function touch() {
    enabled.value = true;
}

function add() {
    colors.value.push({ type: "", color: NEW_ROW_COLOR });
    touch();
    nextTick(() => {
        const inputs = document.querySelectorAll<HTMLInputElement>(".crow .code");
        inputs[inputs.length - 1]?.focus();
    });
}

function remove(index: number) {
    colors.value.splice(index, 1);
    touch();
}

function reset() {
    colors.value = JSON.parse(JSON.stringify(DEFAULT_COLORS));
}
</script>

<template>
    <section aria-labelledby="colors-h">
        <h3 id="colors-h">Couleurs par type de cours</h3>
        <p class="hint opts-intro">
            Le type est celui que Celcat affiche (CM, TD, TP, Examen…), écrit exactement
            pareil. L'aperçu de la semaine se recolore en direct.
        </p>

        <ul class="colors">
            <li v-for="(row, i) in colors" :key="i" class="crow">
                <input
                    v-model="row.color"
                    type="color"
                    :aria-label="`Couleur du type ${row.type || 'sans nom'}`"
                    @input="touch"
                />
                <input
                    v-model="row.type"
                    class="code"
                    type="text"
                    spellcheck="false"
                    autocomplete="off"
                    placeholder="Type"
                    :aria-label="`Type de cours, ligne ${i + 1}`"
                    :aria-describedby="`crow-d-${i}`"
                    @input="touch"
                />
                <p :id="`crow-d-${i}`" class="desc">{{ describeType(row.type) }}</p>
                <button
                    type="button"
                    class="rm"
                    :aria-label="`Retirer le type ${row.type || 'sans nom'}`"
                    @click="remove(i)"
                >
                    <UiIcon name="trash" :size="20" />
                </button>
            </li>
        </ul>

        <div class="color-actions">
            <button type="button" class="btn btn-s" @click="add">
                <UiIcon name="plus" :size="18" />
                Ajouter un type
            </button>
            <button type="button" class="btn btn-s" @click="reset">
                <UiIcon name="refresh" :size="18" />
                Rétablir
            </button>
        </div>

        <label class="check">
            <input v-model="enabled" type="checkbox" />
            <span>
                Appliquer ces couleurs dans mon agenda
                <span class="hint hint-sub">
                    Toutes les applications ne les affichent pas : Apple Calendrier le fait,
                    Google Agenda souvent pas.
                </span>
            </span>
        </label>
    </section>
</template>
