/**
 * Jeu d'icônes dessinées en SVG, un seul trait (1,75 px, bouts carrés) pour
 * tout le site. Les icônes sont décoratives : le sens est porté par le texte
 * ou par l'aria-label du bouton.
 */
const ICONS = {
  search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>',
  close: '<path d="M6 6l12 12M18 6 6 18"/>',
  "chevron-down": '<path d="m6 9 6 6 6-6"/>',
  "chevron-left": '<path d="m15 5-7 7 7 7"/>',
  "chevron-right": '<path d="m9 5 7 7-7 7"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
  alert: '<circle cx="12" cy="12" r="9"/><path d="M12 7v6M12 16.5v.01"/>',
  "calendar-plus":
    '<rect x="3.5" y="5" width="17" height="15.5"/><path d="M3.5 10h17M8 3v4M16 3v4M12 13v4.5M9.75 15.25h4.5"/>',
  copy: '<rect x="9" y="9" width="11" height="11"/><path d="M5 15V4h11"/>',
  week: '<rect x="3.5" y="4.5" width="17" height="15"/><path d="M9.2 4.5v15M14.8 4.5v15M3.5 10h17"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6"/>',
  refresh: '<path d="M20 12a8 8 0 1 1-2.5-5.8M20 4v5h-5"/>',
  "arrow-right": '<path d="M4 12h16m-6-6 6 6-6 6"/>',
  external: '<path d="M14 4h6v6M20 4l-9 9M18 14v6H4V6h6"/>',
  loader: '<path d="M12 3a9 9 0 1 0 9 9"/>',
  contrast: '<circle cx="12" cy="12" r="8"/><path d="M12 4a8 8 0 0 0 0 16z" fill="currentColor"/>',
} as const;

interface Props {
  name: keyof typeof ICONS;
  size?: number;
  class?: string;
}

export default function Icon({ name, size = 20, class: cls }: Props) {
  return (
    <svg
      class={cls}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="1.75"
      stroke-linecap="square"
      stroke-linejoin="miter"
      aria-hidden="true"
      focusable="false"
      // Constante du tableau ci-dessus, jamais une donnée extérieure.
      dangerouslySetInnerHTML={{ __html: ICONS[name] }}
    />
  );
}
