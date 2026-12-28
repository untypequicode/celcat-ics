/**
 * Liste des pages publiques du site : source unique pour le SEO, le
 * sitemap, llms.txt et les liens internes (guides).
 */
export const REPO_URL = "https://github.com/untypequicode/celcat-ics";
export const SITE_NAME = "Celcat → ICS";
// Description du site (< 160 caractères), reprise dans le manifest.
export const SITE_DESCRIPTION =
  "Ton emploi du temps Celcat, de ton université ou de ton école, dans Google Agenda, Apple Calendar ou Outlook. Gratuit, sans compte, mis à jour tout seul.";

export interface SitePage {
  path: string;
  /** Titre de la page (< 60 caractères). */
  title: string;
  /** Meta description (< 160 caractères). */
  description: string;
  /** Libellé court pour les liens et le fil d'Ariane. */
  label: string;
  /** Dernière modification du contenu (AAAA-MM-JJ). */
  lastmod: string;
}

export const HOME_PAGE: SitePage = {
  path: "/",
  title: "Emploi du temps Celcat dans Google Agenda, Apple, Outlook",
  description: SITE_DESCRIPTION,
  label: "Accueil",
  lastmod: "2026-12-13",
};

export const GUIDE_PAGES: SitePage[] = [
  {
    path: "/google-agenda",
    title: "Celcat dans Google Agenda : abonnement pas à pas",
    description:
      "Ajoute ton emploi du temps Celcat à Google Agenda via « À partir de l'URL », sur ordinateur puis sur mobile. Délai de mise à jour et limites expliqués.",
    label: "Google Agenda",
    lastmod: "2026-12-13",
  },
  {
    path: "/apple-calendrier",
    title: "Celcat dans Apple Calendrier (iPhone, iPad, Mac)",
    description:
      "Abonne ton iPhone, iPad ou Mac à ton emploi du temps Celcat avec un calendrier avec abonnement, et règle la fréquence de mise à jour.",
    label: "Apple Calendrier",
    lastmod: "2026-12-13",
  },
  {
    path: "/outlook",
    title: "Celcat dans Outlook : s'abonner à son emploi du temps",
    description:
      "Ajoute ton emploi du temps Celcat à Outlook.com, Outlook sur le web ou Outlook pour ordinateur grâce à un abonnement à un calendrier ICS.",
    label: "Outlook",
    lastmod: "2026-12-13",
  },
  {
    path: "/universite-de-bordeaux",
    title: "Emploi du temps Celcat de l'Université de Bordeaux en ICS",
    description:
      "Retrouve ton groupe sur le Celcat de l'Université de Bordeaux et exporte ton emploi du temps en ICS. Outil étudiant non officiel, gratuit et sans compte.",
    label: "Université de Bordeaux",
    lastmod: "2026-12-13",
  },
];

export const ALL_PAGES: SitePage[] = [HOME_PAGE, ...GUIDE_PAGES];
