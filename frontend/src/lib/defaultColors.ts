/**
 * Couleurs proposées par défaut pour les types de cours (ceux de l'instance par défaut, Bordeaux).
 * Tirées du monde du site (bleu signal, ocre, sauge, brique, rouge sombre)
 * plutôt que des teintes génériques. Elles partent dans le paramètre
 * `colors` du lien : changer cette liste ne touche pas les abonnements
 * déjà créés, seulement les nouveaux liens.
 */
export const DEFAULT_COLORS = [
  { type: "Cours/TD", color: "#009DE0" }, // bleu signal
  { type: "Cours", color: "#E8A33D" }, // ocre
  { type: "TD Machine", color: "#6DBE8C" }, // sauge
  { type: "TP", color: "#1F6F9F" }, // bleu profond
  { type: "QCM", color: "#C8402E" }, // brique
  { type: "DS", color: "#9E2F22" }, // rouge sombre (examens)
];

/** Couleur proposée pour une ligne ajoutée à la main. */
export const NEW_ROW_COLOR = "#8C7B6B";
