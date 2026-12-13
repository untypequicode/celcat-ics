<script setup lang="ts">
import { GUIDE_PAGES } from "#shared/utils/pages";

const page = GUIDE_PAGES.find((guide) => guide.path === "/universite-de-bordeaux")!;
</script>

<template>
    <GuidePage
        :page="page"
        heading="Ton emploi du temps Celcat de l'Université de Bordeaux en ICS"
        intro="Celcat → ICS transforme ton emploi du temps du Celcat de l'Université de Bordeaux en lien d'abonnement pour ton agenda. C'est un projet étudiant indépendant, sans lien avec l'université."
    >
        <section>
            <h2>Retrouver ton groupe</h2>
            <p>
                Le Celcat de l'Université de Bordeaux se trouve sur
                <code>celcat.u-bordeaux.fr/calendar</code>. Sur la
                <NuxtLink to="/">page d'accueil</NuxtLink>, l'instance de Bordeaux est
                proposée par défaut : tu n'as qu'à rechercher ta ressource par son nom.
            </p>
            <ol>
                <li>Choisis le type de ressource : groupe, salle ou matière.</li>
                <li>
                    Tape le nom ou le code de ta formation (le code que tu vois sur ton emploi du
                    temps), puis sélectionne le bon résultat dans la liste.
                </li>
                <li>Choisis la période à exporter, puis génère le lien.</li>
            </ol>
        </section>

        <section>
            <h2>Avec un lien copié depuis Celcat</h2>
            <p>
                Si tu as déjà ouvert ton emploi du temps sur Celcat, copie simplement l'adresse
                affichée dans la barre de ton navigateur, puis colle-la dans l'onglet « Lien
                Celcat » du générateur. L'instance et la ressource sont détectées
                automatiquement.
            </p>
        </section>

        <section>
            <h2>Ajouter le lien à ton agenda</h2>
            <p>Une fois le lien généré, suis le guide correspondant à ton application :</p>
            <ul>
                <li><NuxtLink to="/google-agenda">Google Agenda</NuxtLink></li>
                <li><NuxtLink to="/apple-calendrier">Apple Calendrier (iPhone, iPad, Mac)</NuxtLink></li>
                <li><NuxtLink to="/outlook">Outlook</NuxtLink></li>
            </ul>
        </section>

        <section>
            <h2>Et pour les autres universités ?</h2>
            <p>
                L'outil fonctionne avec les instances Celcat Calendar publiques, pas seulement
                celle de Bordeaux : colle un lien de ton Celcat pour que son adresse soit
                détectée.
            </p>
        </section>

        <section>
            <h2>Ce que ce service n'est pas</h2>
            <p>
                Cet outil n'est ni officiel, ni affilié, ni validé par l'Université de Bordeaux
                ou par l'éditeur de Celcat. Il se contente de reformater des données déjà
                accessibles. Aucun identifiant universitaire n'est demandé. Pour toute
                information importante, comme les examens, la source officielle reste Celcat.
            </p>
        </section>
    </GuidePage>
</template>
