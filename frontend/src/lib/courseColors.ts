/**
 * Correspondance type de cours → couleur, partagée par l'option « Couleurs
 * par type de cours » et l'aperçu de la semaine.
 *
 * Le backend choisit la couleur d'un cours en cherchant son type exact
 * (champ `eventCategory` de Celcat, repris dans la ligne « Type: … » de la
 * description ICS) dans la table `colors` : la correspondance est donc
 * exacte et sensible à la casse, comme ici.
 */
export interface ColorRow {
  type: string;
  color: string;
}

export function colorForType(type: string | null, rows: ColorRow[]): string | null {
  if (!type) return null;
  const row = rows.find((r) => r.type.trim() === type);
  return row ? row.color : null;
}

function luminance(hex: string): number {
  const h = hex.replace("#", "");
  const full = h.length === 3 ? [...h].map((c) => c + c).join("") : h;
  const lin = [0, 2, 4].map((i) => {
    const v = parseInt(full.slice(i, i + 2), 16) / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * lin[0]! + 0.7152 * lin[1]! + 0.0722 * lin[2]!;
}

export function contrast(a: string, b: string): number {
  const la = luminance(a);
  const lb = luminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

const DARK_TEXT = "#120B08";
const LIGHT_TEXT = "#FFFFFF";

/** Couleur de texte la plus lisible (≥ 4,5:1 pour toute teinte moyenne) sur un fond donné. */
export function readableOn(bg: string): string {
  return contrast(bg, LIGHT_TEXT) >= contrast(bg, DARK_TEXT) ? LIGHT_TEXT : DARK_TEXT;
}

const DESCRIPTIONS: Record<string, string> = {
  CM: "Cours magistral",
  TD: "Travaux dirigés",
  TP: "Travaux pratiques",
  Cours: "Cours",
  "Cours/TD": "Cours et travaux dirigés",
  "TD Machine": "Travaux dirigés sur machine",
  QCM: "Questionnaire à choix multiples",
  DS: "Devoir surveillé",
  CC: "Contrôle continu",
  Examen: "Examen",
  Partiel: "Examen partiel",
  Conférence: "Conférence",
  Projet: "Projet",
};

export function describeType(type: string): string {
  return DESCRIPTIONS[type.trim()] ?? "Même nom que dans Celcat";
}
