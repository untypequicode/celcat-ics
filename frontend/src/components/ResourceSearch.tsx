import { useEffect, useRef } from "preact/hooks";
import type { ResourceType } from "../lib/celcatUrl.ts";
import type { Form } from "../lib/form.ts";
import type { Search } from "../lib/search.ts";
import Icon from "./Icon.tsx";

const TYPES: { value: ResourceType; label: string; field: string; placeholder: string }[] = [
  { value: "group", label: "Groupe", field: "Ton groupe", placeholder: "Nom ou code du groupe" },
  { value: "room", label: "Salle", field: "Ta salle", placeholder: "Nom ou numéro de la salle" },
  {
    value: "module",
    label: "Matière",
    field: "Ta matière",
    placeholder: "Nom ou code de la matière",
  },
];

/** Libellé avec, en gras, la partie qui correspond à la saisie. */
function Highlighted({ label, term }: { label: string; term: string }) {
  const i = term ? label.toLowerCase().indexOf(term.toLowerCase()) : -1;
  if (i < 0) return <span class="n">{label}</span>;
  const end = i + term.length;
  return (
    <span class="n">
      {label.slice(0, i)}
      <b>{label.slice(i, end)}</b>
      {label.slice(end)}
    </span>
  );
}

interface Props {
  form: Form;
  search: Search;
  onOpenPaste: () => void;
}

export default function ResourceSearch({ form, search, onOpenPaste }: Props) {
  const input = useRef<HTMLInputElement>(null);
  const current = TYPES.find((t) => t.value === form.resourceType.value)!;
  const showList = search.showList.value;
  const active = search.active.value;
  const term = search.query.value.trim();

  useEffect(() => {
    if (showList) document.getElementById(`opt-${active}`)?.scrollIntoView({ block: "nearest" });
  }, [active, showList]);

  function clear() {
    search.clear();
    input.current?.focus();
  }

  function onKeyDown(e: KeyboardEvent) {
    const last = search.results.value.length - 1;
    const moves: Record<string, number> = {
      ArrowDown: active + 1,
      ArrowUp: active - 1,
      Home: 0,
      End: last,
    };
    if (showList && e.key in moves) search.move(moves[e.key]!);
    else if (e.key === "ArrowDown") {
      if (last >= 0) search.open.value = true;
      else if (term.length >= 2) void search.run();
    } else if (e.key === "Enter" && showList && active >= 0)
      search.choose(search.results.value[active]!);
    else if (e.key === "Escape" && showList) search.open.value = false;
    else if (e.key === "Escape" && term) clear();
    else return;
    e.preventDefault();
  }

  const pasteButton = (
    <button type="button" class="textbtn" onClick={onOpenPaste}>
      colle un lien Celcat
    </button>
  );

  return (
    <div id="field">
      <div class="field-top">
        <label class="lbl" for="q">
          {current.field}
        </label>
        <fieldset>
          <legend class="sr">Type de recherche</legend>
          <div class="seg seg-s">
            {TYPES.map((t) => (
              <label key={t.value}>
                <input
                  type="radio"
                  name="resource-type"
                  value={t.value}
                  checked={t === current}
                  onChange={() => {
                    form.picked.value = null;
                    form.resourceType.value = t.value;
                  }}
                />
                <span>{t.label}</span>
              </label>
            ))}
          </div>
        </fieldset>
      </div>

      <div class={`search${search.query.value ? " has-value" : ""}`}>
        <Icon class="mag" name="search" size={22} />
        <input
          id="q"
          ref={input}
          value={search.query.value}
          onInput={(e) => search.type(e.currentTarget.value)}
          type="text"
          role="combobox"
          aria-autocomplete="list"
          aria-controls="resource-list"
          aria-describedby="q-help"
          aria-expanded={showList ? "true" : "false"}
          aria-activedescendant={showList && active >= 0 ? `opt-${active}` : undefined}
          autocomplete="off"
          autocapitalize="off"
          spellcheck={false}
          enterkeyhint="search"
          placeholder={current.placeholder}
          onKeyDown={onKeyDown}
          onFocus={() => {
            if (!form.picked.value && search.results.value.length) search.open.value = true;
          }}
          onBlur={() =>
            setTimeout(() => {
              if (document.activeElement !== input.current) search.open.value = false;
            }, 120)
          }
        />
        {search.loading.value && (
          <span class="spin" aria-hidden="true">
            <Icon name="loader" size={20} />
          </span>
        )}
        {search.query.value && (
          <button class="clear" type="button" aria-label="Effacer la recherche" onClick={clear}>
            <Icon name="close" size={18} />
          </button>
        )}
      </div>
      <p id="q-help" class="sr">
        Tape au moins deux lettres, puis utilise les flèches haut et bas et Entrée pour choisir.
      </p>

      <ul
        id="resource-list"
        class="listbox"
        role="listbox"
        aria-label={`Résultats : ${current.label.toLowerCase()}`}
        hidden={!showList}
      >
        {search.results.value.map((item, i) => (
          <li
            id={`opt-${i}`}
            key={item.id}
            class="opt"
            role="option"
            aria-selected={i === active ? "true" : "false"}
            onMouseDown={(e) => e.preventDefault()}
            onMouseMove={() => (search.active.value = i)}
            onClick={() => search.choose(item)}
          >
            <Highlighted label={item.label} term={term} />
            {item.dept && <span class="s">{item.dept}</span>}
          </li>
        ))}
      </ul>

      {search.showEmpty.value ? (
        <p class="empty">
          Aucun résultat pour « {term} ». Essaie une partie du code ou du nom, ou {pasteButton}.
        </p>
      ) : (
        search.failed.value && (
          <p class="empty" role="alert">
            La recherche ne répond pas. Réessaie dans un instant, ou {pasteButton}.
          </p>
        )
      )}
      <p class="sr" role="status" aria-live="polite">
        {search.live.value}
      </p>
    </div>
  );
}
