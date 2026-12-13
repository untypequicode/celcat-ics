<script setup lang="ts">
import { DEFAULT_BASE_URL, instanceLabel, normalizeBaseUrl } from "~/utils/instances";

/**
 * Choix de l'instance Celcat, juste au-dessus de la recherche : une ligne
 * « Celcat de l'Université de Bordeaux · Changer » qui s'ouvre sur un champ
 * où coller l'adresse du Celcat de son établissement.
 */
const baseUrl = defineModel<string>("baseUrl", { required: true });

const editing = ref(false);
const draft = ref("");
const error = ref("");
const inputEl = ref<HTMLInputElement>();
const toggleEl = ref<HTMLButtonElement>();

const label = computed(() => instanceLabel(baseUrl.value));
const isDefault = computed(() => normalizeBaseUrl(baseUrl.value) === DEFAULT_BASE_URL);

function open() {
    draft.value = isDefault.value ? "" : baseUrl.value;
    error.value = "";
    editing.value = true;
    nextTick(() => inputEl.value?.focus());
}

function close() {
    editing.value = false;
    nextTick(() => toggleEl.value?.focus());
}

function apply() {
    const value = normalizeBaseUrl(draft.value);
    if (!value) {
        error.value = "Colle l'adresse complète, qui commence par https://";
        return;
    }
    baseUrl.value = value;
    close();
}

function reset() {
    baseUrl.value = DEFAULT_BASE_URL;
    close();
}
</script>

<template>
    <div class="inst">
        <p v-if="!editing" class="inst-line">
            <span>Celcat {{ label.prefix }}<strong>{{ label.name }}</strong></span>
            <button
                ref="toggleEl"
                type="button"
                class="textbtn"
                aria-controls="inst-form"
                :aria-expanded="editing ? 'true' : 'false'"
                @click="open"
            >
                Changer d'établissement
            </button>
        </p>

        <form v-else id="inst-form" class="inst-form" @submit.prevent="apply" @keydown.esc="close">
            <label class="lbl-s" for="inst-url">Adresse du Celcat de ton établissement</label>
            <input
                id="inst-url"
                ref="inputEl"
                v-model="draft"
                class="in"
                type="url"
                inputmode="url"
                autocomplete="off"
                spellcheck="false"
                placeholder="https://celcat.ton-universite.fr/calendar"
                :aria-invalid="error ? 'true' : 'false'"
                :aria-describedby="error ? 'inst-url-err' : 'inst-url-h'"
            />
            <p v-if="error" id="inst-url-err" class="err" role="alert">
                <UiIcon name="alert" :size="16" />
                <span>{{ error }}</span>
            </p>
            <p v-else id="inst-url-h" class="hint">
                Ouvre l'emploi du temps de ton école dans le navigateur et copie l'adresse : un lien
                complet marche aussi. Fonctionne avec les instances Celcat Calendar publiques.
            </p>
            <div class="inst-actions">
                <button type="submit" class="btn btn-s">Utiliser ce Celcat</button>
                <button v-if="!isDefault" type="button" class="textbtn" @click="reset">
                    Revenir à Bordeaux
                </button>
                <button type="button" class="textbtn" @click="close">Annuler</button>
            </div>
        </form>
    </div>
</template>
