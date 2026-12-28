import { type Signal, useSignal } from "@preact/signals";
import { useLayoutEffect, useRef } from "preact/hooks";
import { DEFAULT_BASE_URL, instanceLabel, normalizeBaseUrl } from "../lib/instances.ts";
import Icon from "./Icon.tsx";

/**
 * Choix de l'instance Celcat, juste au-dessus de la recherche : une ligne
 * « Celcat de l'Université de Bordeaux · Changer » qui s'ouvre sur un champ
 * où coller l'adresse du Celcat de son établissement.
 */
export default function InstancePicker({ baseUrl }: { baseUrl: Signal<string> }) {
  const editing = useSignal(false);
  const draft = useSignal("");
  const error = useSignal("");
  const input = useRef<HTMLInputElement>(null);
  const toggle = useRef<HTMLButtonElement>(null);
  const used = useRef(false);

  // Le focus suit l'ouverture et la fermeture (mais pas le premier affichage).
  useLayoutEffect(() => {
    if (used.current) (editing.value ? input : toggle).current?.focus();
  }, [editing.value]);

  const isDefault = normalizeBaseUrl(baseUrl.value) === DEFAULT_BASE_URL;
  const close = () => (editing.value = false);

  function open() {
    used.current = true;
    draft.value = isDefault ? "" : baseUrl.value;
    error.value = "";
    editing.value = true;
  }

  function apply(e: Event) {
    e.preventDefault();
    const value = normalizeBaseUrl(draft.value);
    if (!value) {
      error.value = "Colle l'adresse complète, qui commence par https://";
      return;
    }
    baseUrl.value = value;
    close();
  }

  if (!editing.value) {
    const label = instanceLabel(baseUrl.value);
    return (
      <div class="inst">
        <p class="inst-line">
          <span>
            Celcat {label.prefix}
            <strong>{label.name}</strong>
          </span>
          <button
            ref={toggle}
            type="button"
            class="textbtn"
            aria-controls="inst-form"
            aria-expanded="false"
            onClick={open}
          >
            Changer d'établissement
          </button>
        </p>
      </div>
    );
  }
  return (
    <div class="inst">
      <form
        id="inst-form"
        class="inst-form"
        onSubmit={apply}
        onKeyDown={(e) => e.key === "Escape" && close()}
      >
        <label class="lbl-s" for="inst-url">
          Adresse du Celcat de ton établissement
        </label>
        <input
          id="inst-url"
          ref={input}
          value={draft.value}
          onInput={(e) => (draft.value = e.currentTarget.value)}
          class="in"
          // `type="url"` ferait valider (et bloquer) l'envoi par le navigateur, avec son propre message.
          type="text"
          inputMode="url"
          autocomplete="off"
          spellcheck={false}
          placeholder="https://celcat.ton-universite.fr/calendar"
          aria-invalid={error.value ? "true" : "false"}
          aria-describedby={error.value ? "inst-url-err" : "inst-url-h"}
        />
        {error.value ? (
          <p id="inst-url-err" class="err" role="alert">
            <Icon name="alert" size={16} />
            <span>{error.value}</span>
          </p>
        ) : (
          <p id="inst-url-h" class="hint">
            Ouvre l'emploi du temps de ton école dans le navigateur et copie l'adresse : un lien
            complet marche aussi. Fonctionne avec les instances Celcat Calendar publiques.
          </p>
        )}
        <div class="inst-actions">
          <button type="submit" class="btn btn-s">
            Utiliser ce Celcat
          </button>
          {!isDefault && (
            <button
              type="button"
              class="textbtn"
              onClick={() => {
                baseUrl.value = DEFAULT_BASE_URL;
                close();
              }}
            >
              Revenir à Bordeaux
            </button>
          )}
          <button type="button" class="textbtn" onClick={close}>
            Annuler
          </button>
        </div>
      </form>
    </div>
  );
}
