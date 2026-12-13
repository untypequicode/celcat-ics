<script setup lang="ts">
import { GUIDE_PAGES } from "#shared/utils/pages";

const page = GUIDE_PAGES.find((guide) => guide.path === "/outlook")!;
</script>

<template>
    <GuidePage
        :page="page"
        heading="Ajouter ton emploi du temps Celcat à Outlook"
        intro="Outlook sait s'abonner à un calendrier ICS publié sur le web : ton emploi du temps Celcat y apparaît et se met à jour automatiquement."
    >
        <section>
            <h2>Avant de commencer</h2>
            <p>
                Il te faut le lien de ton emploi du temps. Génère-le depuis
                <NuxtLink to="/">la page d'accueil</NuxtLink> : le bouton « Outlook.com » peut aussi
                pré-remplir l'abonnement pour toi une fois le lien créé.
            </p>
        </section>

        <section>
            <h2>Outlook.com et Outlook sur le web</h2>
            <ol>
                <li>Connecte-toi à Outlook sur le web et ouvre le <strong>Calendrier</strong>.</li>
                <li>Clique sur <strong>Ajouter un calendrier</strong>.</li>
                <li>Choisis <strong>S'abonner à partir du web</strong>.</li>
                <li>Colle ton lien ICS dans le champ prévu.</li>
                <li>Donne un nom à ton calendrier, choisis une couleur, puis clique sur <strong>Importer</strong>.</li>
            </ol>
            <p>
                Le calendrier apparaît dans ta liste. Outlook le rafraîchit régulièrement, mais
                sans garantie de délai précis : un changement peut mettre un moment à apparaître.
            </p>
        </section>

        <section>
            <h2>Outlook pour ordinateur</h2>
            <p>
                Les menus varient selon la version d'Outlook. Dans la version classique, l'option
                se trouve en général dans les paramètres du compte, onglet « Calendriers
                Internet », avec un bouton pour ajouter un abonnement. La solution la plus simple
                reste d'abonner ton compte Outlook.com ou Microsoft 365 depuis le web, comme
                ci-dessus : le calendrier est ensuite synchronisé avec l'application sur ton
                ordinateur.
            </p>
        </section>

        <section>
            <h2>Un doute sur la source ?</h2>
            <p>
                Ce service est un outil étudiant non officiel. Vérifie toujours les horaires
                importants, comme les examens, sur Celcat. Pour un autre agenda, consulte le
                guide <NuxtLink to="/google-agenda">Google Agenda</NuxtLink> ou
                <NuxtLink to="/apple-calendrier">Apple Calendrier</NuxtLink>.
            </p>
        </section>
    </GuidePage>
</template>
