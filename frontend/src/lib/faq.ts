/**
 * Questions fréquentes, affichées sur la page et reprises dans les données
 * structurées (FAQPage) : un seul endroit à maintenir pour les deux.
 */
export interface FaqItem {
  question: string;
  answer: string;
}

export const FAQ: FaqItem[] = [
  {
    question: "Comment mettre mon emploi du temps Celcat dans Google Agenda ?",
    answer:
      "Recherche ton groupe, ta salle ou ta matière, choisis la période puis appuie sur « Ajouter à mon agenda ». Tu peux aussi copier le lien et l'ajouter dans Google Agenda via « Autres agendas » puis « À partir de l'URL ». Ton emploi du temps se met ensuite à jour tout seul.",
  },
  {
    question: "Est-ce que ça marche avec Apple Calendar (iPhone, Mac) et Outlook ?",
    answer:
      "Oui. Le lien est un calendrier ICS standard : le lien « Apple Calendrier » ouvre l'abonnement directement sur iPhone, iPad et Mac, et le lien « Outlook » fait de même pour Outlook. Thunderbird, Proton Calendar et les autres applications compatibles iCal fonctionnent aussi avec le lien copié.",
  },
  {
    question: "À quelle fréquence le calendrier est-il mis à jour ?",
    answer:
      "Les données sont relues sur Celcat dès qu'elles ont plus de 5 minutes. Le rythme réel dépend ensuite de ton application : Apple Calendrier et Outlook se rafraîchissent environ toutes les heures, Google Agenda peut mettre jusqu'à une journée.",
  },
  {
    question: "Que se passe-t-il si Celcat est en panne ?",
    answer:
      "Le service garde une copie de secours de ton emploi du temps pendant 30 jours. Si Celcat ne répond plus, c'est cette copie qui est servie : ton calendrier ne se vide pas.",
  },
  {
    question: "Est-ce que ça marche avec mon université ou mon école ?",
    answer:
      "Oui, si ton établissement utilise Celcat Calendar avec un emploi du temps consultable sans connexion. Au-dessus de la recherche, appuie sur « Changer d'établissement » et colle l'adresse de ton Celcat (un lien complet vers ton emploi du temps marche aussi). L'instance de l'Université de Bordeaux est celle par défaut, et la plus testée.",
  },
  {
    question: "Faut-il un compte ou un mot de passe ?",
    answer:
      "Non. Aucun compte n'est nécessaire et aucun identifiant universitaire n'est demandé : le service lit uniquement l'emploi du temps public, comme ton navigateur le fait sur Celcat.",
  },
  {
    question: "Quelles données sont enregistrées ?",
    answer:
      "Rien qui permette de te reconnaître. Pour savoir si le service est utile, il compte les calendriers encore suivis et les applications d'agenda utilisées. Ton adresse IP, le texte de tes recherches et le nom de ton calendrier ne sont pas enregistrés dans ces statistiques.",
  },
  {
    question: "Le service est-il gratuit et officiel ?",
    answer:
      "Il est gratuit et open source, mais ce n'est pas un service officiel : c'est un projet étudiant indépendant, sans lien avec l'université ni avec l'éditeur de Celcat. Vérifie toujours les informations importantes (examens) sur la source officielle.",
  },
];
