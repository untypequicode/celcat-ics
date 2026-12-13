<script setup lang="ts">
import { GUIDE_PAGES } from "#shared/utils/pages";

const page = GUIDE_PAGES.find((guide) => guide.path === "/apple-calendrier")!;
</script>

<template>
    <GuidePage
        :page="page"
        heading="Ajouter ton emploi du temps Celcat à Apple Calendrier"
        intro="Sur iPhone, iPad ou Mac, ton emploi du temps Celcat s'ajoute comme un calendrier avec abonnement : il reste à jour tout seul."
    >
        <section>
            <h2>Avant de commencer</h2>
            <p>
                Génère ton lien depuis <NuxtLink to="/">la page d'accueil</NuxtLink>. Une fois le
                lien créé, le bouton « Apple Calendar » ouvre directement l'abonnement. Sinon,
                copie le lien et suis les étapes ci-dessous.
            </p>
        </section>

        <section>
            <h2>Sur iPhone et iPad</h2>
            <ol>
                <li>
                    Ouvre <strong>Réglages</strong>, puis <strong>Calendrier</strong> (depuis
                    iOS 18 : <strong>Réglages</strong>, <strong>Apps</strong>, puis
                    <strong>Calendrier</strong>).
                </li>
                <li>Touche <strong>Comptes</strong>, puis <strong>Ajouter un compte</strong>.</li>
                <li>Choisis <strong>Autre</strong>.</li>
                <li>Touche <strong>Ajouter un calendrier avec abonnement</strong>.</li>
                <li>Colle ton lien dans le champ « Serveur », puis touche <strong>Suivant</strong>.</li>
                <li>Touche <strong>Enregistrer</strong>.</li>
            </ol>
        </section>

        <section>
            <h2>Sur Mac</h2>
            <ol>
                <li>Ouvre l'application <strong>Calendrier</strong>.</li>
                <li>Dans la barre de menus, choisis <strong>Fichier</strong>, puis <strong>Nouvel abonnement à un calendrier</strong>.</li>
                <li>Colle ton lien, puis clique sur <strong>S'abonner</strong>.</li>
                <li>
                    Choisis le nom, la couleur et l'emplacement du calendrier, ainsi que la
                    fréquence de mise à jour.
                </li>
            </ol>
        </section>

        <section>
            <h2>Le lien webcal</h2>
            <p>
                Un lien commençant par <code>webcal://</code> est simplement un lien ICS que le
                système ouvre dans l'application Calendrier. Si tu en as un, il suffit de le
                toucher ou de le coller dans Safari pour que l'abonnement te soit proposé.
                Remplacer <code>https://</code> par <code>webcal://</code> au début du lien
                généré donne le même résultat.
            </p>
        </section>

        <section>
            <h2>Fréquence de mise à jour</h2>
            <p>
                Sur Mac, tu choisis la fréquence au moment de l'abonnement (par exemple toutes
                les heures) et tu peux la modifier ensuite dans les informations du calendrier.
                Sur iPhone et iPad, la récupération des données dépend du réglage général de
                l'appareil : va dans Réglages, Calendrier, Comptes, puis « Nouvelles données »
                pour choisir entre push, récupération à intervalles réguliers ou manuel.
            </p>
        </section>

        <section>
            <h2>Aller plus loin</h2>
            <p>
                Tu utilises aussi un autre agenda ? Voir le guide
                <NuxtLink to="/google-agenda">Google Agenda</NuxtLink>.
            </p>
        </section>
    </GuidePage>
</template>
