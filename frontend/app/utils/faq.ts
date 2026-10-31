/**
 * Questions fréquentes, affichées sur la page et reprises dans les données
 * structurées (FAQPage) : un seul endroit à maintenir pour les deux.
 */
export const FAQ: { question: string; answer: string }[] = [
  {
    question: "Comment mettre mon emploi du temps Celcat dans Google Agenda ?",
    answer:
      "Recherche ton groupe, ta salle ou ta matière, génère le lien puis clique sur « Google Calendar ». Tu peux aussi copier le lien et l'ajouter dans Google Agenda via « Autres agendas » → « À partir de l'URL ». Ton emploi du temps se met ensuite à jour tout seul.",
  },
  {
    question: "Est-ce que ça marche avec Apple Calendar (iPhone, Mac) et Outlook ?",
    answer:
      "Oui. Le lien est un calendrier ICS standard : le bouton « Apple Calendar » ouvre l'abonnement directement sur iPhone, iPad et Mac, et le bouton « Outlook.com » fait de même pour Outlook. Thunderbird, Proton Calendar et les autres applications compatibles iCal fonctionnent aussi avec le lien copié.",
  },
  {
    question: "À quelle fréquence le calendrier est-il mis à jour ?",
    answer:
      "Les données sont relues sur Celcat dès qu'elles ont plus de 5 minutes. Le rythme réel dépend ensuite de ton application : Apple Calendar et Outlook se rafraîchissent environ toutes les heures, Google Agenda peut mettre jusqu'à une journée.",
  },
  {
    question: "Que se passe-t-il si Celcat est en panne ?",
    answer:
      "Le service garde une copie de secours de ton emploi du temps pendant 30 jours. Si Celcat ne répond plus, c'est cette copie qui est servie : ton calendrier ne se vide pas.",
  },
  {
    question: "Est-ce compatible avec d'autres universités que Bordeaux ?",
    answer:
      "Oui, avec toute instance Celcat Calendar publique. Colle simplement un lien de ton Celcat dans l'onglet « Lien Celcat » : l'adresse de l'instance est détectée automatiquement.",
  },
  {
    question: "Faut-il un compte ou un mot de passe ?",
    answer:
      "Non. Aucun compte n'est nécessaire et aucun identifiant universitaire n'est demandé : le service lit uniquement l'emploi du temps public, comme ton navigateur le fait sur Celcat.",
  },
  {
    question: "Le service est-il gratuit et officiel ?",
    answer:
      "Il est gratuit et open source, mais ce n'est pas un service officiel : c'est un projet étudiant indépendant, sans lien avec l'université ni avec l'éditeur de Celcat. Vérifie toujours les informations importantes (examens) sur la source officielle.",
  },
];
