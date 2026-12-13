<script setup lang="ts">
import { GUIDE_PAGES } from "#shared/utils/pages";

const page = GUIDE_PAGES.find((guide) => guide.path === "/google-agenda")!;
</script>

<template>
    <GuidePage
        :page="page"
        heading="Ajouter ton emploi du temps Celcat à Google Agenda"
        intro="Une fois ton lien d'abonnement généré, Google Agenda affiche ton emploi du temps Celcat à côté de tes autres événements et le met à jour sans que tu aies à y toucher."
    >
        <section>
            <h2>Avant de commencer</h2>
            <p>
                Il te faut le lien ICS de ton emploi du temps. Si tu ne l'as pas encore,
                <NuxtLink to="/">génère-le depuis la page d'accueil</NuxtLink> : recherche ton
                groupe, choisis la période puis copie le lien.
            </p>
        </section>

        <section>
            <h2>Sur ordinateur (Google Agenda web)</h2>
            <ol>
                <li>Ouvre <strong>calendar.google.com</strong> depuis un navigateur.</li>
                <li>
                    Dans la colonne de gauche, repère <strong>Autres agendas</strong> et clique sur
                    le <strong>+</strong> à côté.
                </li>
                <li>Choisis <strong>À partir de l'URL</strong>.</li>
                <li>Colle le lien copié depuis le générateur, puis clique sur <strong>Ajouter l'agenda</strong>.</li>
                <li>
                    L'agenda apparaît dans « Autres agendas ». Tu peux le renommer et changer sa
                    couleur depuis ses paramètres.
                </li>
            </ol>
        </section>

        <section>
            <h2>Sur téléphone</h2>
            <p>
                L'application Google Agenda sur mobile ne permet pas d'ajouter un agenda à
                partir d'une URL. Il faut donc faire l'ajout une première fois depuis la version
                web, comme ci-dessus, avec le compte Google utilisé sur ton téléphone.
            </p>
            <p>
                Ouvre ensuite l'application, puis va dans le menu et dans les réglages pour
                vérifier que l'agenda est bien coché dans la liste, afin qu'il soit
                synchronisé et affiché.
            </p>
        </section>

        <section>
            <h2>Combien de temps avant la mise à jour ?</h2>
            <p>
                Google rafraîchit lui-même les agendas ajoutés par URL, à son rythme : cela peut
                prendre jusqu'à 24 heures avant qu'un changement de salle ou d'horaire apparaisse.
                Ce délai ne dépend ni de ton Celcat ni de ce service, et il n'est pas possible de
                le réduire côté Google Agenda.
            </p>
            <p>
                Si tu as besoin de voir un changement très vite, vérifie l'emploi du temps
                directement sur Celcat. Pour un rafraîchissement plus fréquent, le guide
                <NuxtLink to="/apple-calendrier">Apple Calendrier</NuxtLink> ou celui d'<NuxtLink to="/outlook">Outlook</NuxtLink>
                peuvent mieux convenir.
            </p>
        </section>

        <section>
            <h2>Si l'agenda n'apparaît pas</h2>
            <ul>
                <li>Vérifie que le lien est copié en entier, sans espace avant ou après.</li>
                <li>Attends quelques minutes : l'import initial n'est pas toujours instantané.</li>
                <li>Si ton Celcat est en panne, une copie de secours est servie pendant 30 jours.</li>
            </ul>
        </section>
    </GuidePage>
</template>
