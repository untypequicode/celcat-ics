<script setup lang="ts">
const open = defineModel<boolean>("open", { required: true });
const celcatUrl = defineModel<string>("celcatUrl", { required: true });
const calendarName = defineModel<string>("calendarName", { required: true });
const baseUrl = defineModel<string>("baseUrl", { required: true });
const cookie = defineModel<string>("cookie", { required: true });
const pastDays = defineModel<number>("pastDays", { required: true });
const futureDays = defineModel<number>("futureDays", { required: true });
const enabled = defineModel<boolean>("colorsEnabled", { required: true });
const colors = defineModel<{ type: string; color: string }[]>("colors", { required: true });

const props = defineProps<{
    rolling: boolean;
    placeholderName: string;
    detectedHost: string | null;
    pasteError: string;
    baseUrlError: string;
    daysError: string;
    tokenState: "idle" | "loading" | "ready" | "error" | "unavailable";
    tokenError: string;
}>();

// Les champs numériques passent par du texte : une saisie vide reste invalide
// au lieu d'être silencieusement lue comme 0.
const pastText = computed({
    get: () => (Number.isNaN(pastDays.value) ? "" : String(pastDays.value)),
    set: (v: string) => (pastDays.value = v.trim() === "" ? NaN : Number(v)),
});
const futureText = computed({
    get: () => (Number.isNaN(futureDays.value) ? "" : String(futureDays.value)),
    set: (v: string) => (futureDays.value = v.trim() === "" ? NaN : Number(v)),
});

const pasteEl = ref<HTMLInputElement>();
defineExpose({
    focusPaste() {
        open.value = true;
        nextTick(() => setTimeout(() => pasteEl.value?.focus(), 60));
    },
});

const cookieDescribe = computed(() =>
    props.tokenState === "error" || props.tokenState === "unavailable" ? "cookie-err" : "cookie-h",
);

const pasteDescribe = computed(() => (props.pasteError ? "paste-err" : "paste-msg"));
</script>

<template>
    <div class="more">
        <button
            id="more-btn"
            type="button"
            class="more-btn"
            :aria-expanded="open ? 'true' : 'false'"
            aria-controls="opts"
            @click="open = !open"
        >
            <span>
                <span class="t">Plus d'options</span>
                <small>Lien Celcat, nom, couleurs, instance, cookie</small>
            </span>
            <UiIcon name="chevron-down" :size="20" />
        </button>

        <div class="reveal" :class="{ open }" :inert="open ? undefined : true">
            <div class="inner">
                <div id="opts" class="opts" role="group" aria-labelledby="more-btn">
                    <section>
                        <label class="lbl-s" for="paste">
                            Tu as déjà un lien Celcat ? Colle-le ici
                        </label>
                        <input
                            id="paste"
                            ref="pasteEl"
                            v-model.trim="celcatUrl"
                            class="in"
                            type="url"
                            inputmode="url"
                            autocomplete="off"
                            placeholder="https://celcat.u-bordeaux.fr/calendar/…"
                            :aria-invalid="pasteError ? 'true' : 'false'"
                            :aria-describedby="pasteDescribe"
                        />
                        <p v-if="pasteError" id="paste-err" class="err">
                            <UiIcon name="alert" :size="16" />
                            <span>{{ pasteError }}</span>
                        </p>
                        <p v-else id="paste-msg" class="hint" role="status">
                            <template v-if="detectedHost">
                                Lien reconnu : instance {{ detectedHost }}.
                            </template>
                            <template v-else>
                                Le groupe, la salle ou la matière et l'instance sont détectés
                                automatiquement.
                            </template>
                        </p>
                    </section>

                    <section v-if="rolling" aria-labelledby="days-h">
                        <h3 id="days-h">Période glissante</h3>
                        <div class="days2">
                            <div>
                                <label class="lbl-s" for="past">Jours passés</label>
                                <input
                                    id="past"
                                    v-model="pastText"
                                    class="in mono"
                                    inputmode="numeric"
                                    autocomplete="off"
                                    :aria-invalid="daysError ? 'true' : 'false'"
                                    :aria-describedby="daysError ? 'days-err' : undefined"
                                />
                            </div>
                            <div>
                                <label class="lbl-s" for="future">Jours à venir</label>
                                <input
                                    id="future"
                                    v-model="futureText"
                                    class="in mono"
                                    inputmode="numeric"
                                    autocomplete="off"
                                    :aria-invalid="daysError ? 'true' : 'false'"
                                    :aria-describedby="daysError ? 'days-err' : undefined"
                                />
                            </div>
                        </div>
                        <p v-if="daysError" id="days-err" class="err">
                            <UiIcon name="alert" :size="16" />
                            <span>{{ daysError }}</span>
                        </p>
                    </section>

                    <section>
                        <label class="lbl-s" for="cal-name">Nom du calendrier</label>
                        <input
                            id="cal-name"
                            v-model="calendarName"
                            class="in"
                            type="text"
                            autocomplete="off"
                            :placeholder="placeholderName"
                        />
                    </section>

                    <FormColorOptions v-model:enabled="enabled" v-model:colors="colors" />

                    <section>
                        <label class="lbl-s" for="inst">Instance Celcat</label>
                        <input
                            id="inst"
                            v-model="baseUrl"
                            class="in"
                            type="url"
                            inputmode="url"
                            autocomplete="off"
                            :aria-invalid="baseUrlError ? 'true' : 'false'"
                            :aria-describedby="baseUrlError ? 'inst-err' : 'inst-h'"
                        />
                        <p v-if="baseUrlError" id="inst-err" class="err">
                            <UiIcon name="alert" :size="16" />
                            <span>{{ baseUrlError }}</span>
                        </p>
                        <p v-else id="inst-h" class="hint">
                            Change-la seulement si ton université n'est pas Bordeaux.
                        </p>
                    </section>

                    <section>
                        <label class="lbl-s" for="cookie">Cookie de session (rare)</label>
                        <textarea
                            id="cookie"
                            v-model="cookie"
                            class="in"
                            rows="3"
                            autocomplete="off"
                            spellcheck="false"
                            placeholder="cle1=valeur1; cle2=valeur2"
                            :aria-invalid="tokenState === 'error' || tokenState === 'unavailable' ? 'true' : 'false'"
                            :aria-describedby="cookieDescribe"
                        />
                        <p v-if="tokenState === 'unavailable'" id="cookie-err" class="err">
                            <UiIcon name="alert" :size="16" />
                            <span>
                                Option indisponible sur ce serveur. Vide ce champ pour récupérer
                                ton lien.
                            </span>
                        </p>
                        <p v-else-if="tokenState === 'error'" id="cookie-err" class="err">
                            <UiIcon name="alert" :size="16" />
                            <span>{{ tokenError }}</span>
                        </p>
                        <p v-else-if="tokenState === 'loading'" class="hint" role="status">
                            Sécurisation du cookie…
                        </p>
                        <p id="cookie-h" class="hint">
                            Inutile pour la plupart des Celcat publics : à fournir seulement si
                            le tien exige une connexion. Tu le trouves dans l'en-tête
                            <code class="mono">Cookie</code> de la requête
                            <code class="mono">GetCalendarData</code> (outils développeur, onglet
                            Réseau). Le lien généré ne contient pas ton cookie, mais un jeton
                            chiffré. <strong>Quiconque a ce lien peut tout de même lire ce
                            calendrier : ne le partage jamais.</strong>
                        </p>
                    </section>
                </div>
            </div>
        </div>
    </div>
</template>
