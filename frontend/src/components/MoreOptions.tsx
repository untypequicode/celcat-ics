import type { Signal } from "@preact/signals";
import type { ComponentChildren } from "preact";
import { describeType, type ColorRow } from "../lib/courseColors.ts";
import { NEW_ROW_COLOR } from "../lib/defaultColors.ts";
import { defaultColors, type Form } from "../lib/form.ts";
import Icon from "./Icon.tsx";

function FieldError({ id, children }: { id: string; children: ComponentChildren }) {
  return (
    <p id={id} class="err">
      <Icon name="alert" size={16} />
      <span>{children}</span>
    </p>
  );
}

function ColorOptions({ form }: { form: Form }) {
  const rows = form.colors.value;

  // Modifier une couleur signifie qu'on veut l'appliquer dans l'agenda.
  function change(next: ColorRow[]) {
    form.colors.value = next;
    form.useColors.value = true;
  }
  const edit = (i: number, part: Partial<ColorRow>) =>
    change(rows.map((r, k) => (k === i ? { ...r, ...part } : r)));

  function add() {
    change([...rows, { type: "", color: NEW_ROW_COLOR }]);
    setTimeout(() => {
      const inputs = document.querySelectorAll<HTMLInputElement>(".crow .code");
      inputs[inputs.length - 1]?.focus();
    });
  }

  return (
    <section aria-labelledby="colors-h">
      <h3 id="colors-h">Couleurs par type de cours</h3>
      <p class="hint opts-intro">
        Le type est celui que Celcat affiche (CM, TD, TP, Examen…), écrit exactement pareil.
        L'aperçu de la semaine se recolore en direct.
      </p>

      <ul class="colors">
        {rows.map((row, i) => (
          <li key={i} class="crow">
            <input
              type="color"
              value={row.color}
              aria-label={`Couleur du type ${row.type || "sans nom"}`}
              onInput={(e) => edit(i, { color: e.currentTarget.value })}
            />
            <input
              class="code"
              type="text"
              value={row.type}
              spellcheck={false}
              autocomplete="off"
              placeholder="Type"
              aria-label={`Type de cours, ligne ${i + 1}`}
              aria-describedby={`crow-d-${i}`}
              onInput={(e) => edit(i, { type: e.currentTarget.value })}
            />
            <p id={`crow-d-${i}`} class="desc">
              {describeType(row.type)}
            </p>
            <button
              type="button"
              class="rm"
              aria-label={`Retirer le type ${row.type || "sans nom"}`}
              onClick={() => change(rows.filter((_, k) => k !== i))}
            >
              <Icon name="trash" size={20} />
            </button>
          </li>
        ))}
      </ul>

      <div class="color-actions">
        <button type="button" class="btn btn-s" onClick={add}>
          <Icon name="plus" size={18} />
          Ajouter un type
        </button>
        <button
          type="button"
          class="btn btn-s"
          onClick={() => (form.colors.value = defaultColors())}
        >
          <Icon name="refresh" size={18} />
          Rétablir
        </button>
      </div>

      <label class="check">
        <input
          type="checkbox"
          checked={form.useColors.value}
          onChange={(e) => (form.useColors.value = e.currentTarget.checked)}
        />
        <span>
          Appliquer ces couleurs dans mon agenda{" "}
          <span class="hint hint-sub">
            Toutes les applications ne les affichent pas : Apple Calendrier le fait, Google Agenda
            souvent pas.
          </span>
        </span>
      </label>
    </section>
  );
}

export default function MoreOptions({ form, open }: { form: Form; open: Signal<boolean> }) {
  const { link, error: pasteError } = form.pasted.value;
  const daysError = form.daysError.value;
  const daysField = (id: string, label: string, value: Signal<string>) => (
    <div>
      <label class="lbl-s" for={id}>
        {label}
      </label>
      <input
        id={id}
        value={value.value}
        onInput={(e) => (value.value = e.currentTarget.value)}
        class="in mono"
        inputMode="numeric"
        autocomplete="off"
        aria-invalid={daysError ? "true" : "false"}
        aria-describedby={daysError ? "days-err" : undefined}
      />
    </div>
  );

  return (
    <div class="more">
      <button
        id="more-btn"
        type="button"
        class="more-btn"
        aria-expanded={open.value ? "true" : "false"}
        aria-controls="opts"
        onClick={() => (open.value = !open.value)}
      >
        <span>
          <span class="t">Plus d'options</span>
          <small>Lien Celcat, période, nom, couleurs</small>
        </span>
        <Icon name="chevron-down" size={20} />
      </button>

      <div class={`reveal${open.value ? " open" : ""}`} inert={!open.value}>
        <div class="inner">
          <div id="opts" class="opts" role="group" aria-labelledby="more-btn">
            <section>
              <label class="lbl-s" for="paste">
                Tu as déjà un lien Celcat ? Colle-le ici
              </label>
              <input
                id="paste"
                value={form.celcatUrl.value}
                onInput={(e) => form.paste(e.currentTarget.value)}
                class="in"
                type="url"
                inputMode="url"
                autocomplete="off"
                placeholder="https://celcat.ton-universite.fr/calendar/cal?…"
                aria-invalid={pasteError ? "true" : "false"}
                aria-describedby={pasteError ? "paste-err" : "paste-msg"}
              />
              {pasteError ? (
                <FieldError id="paste-err">{pasteError}</FieldError>
              ) : (
                <p id="paste-msg" class="hint" role="status">
                  {link
                    ? `Lien reconnu : instance ${new URL(link.baseUrl).host}.`
                    : "Le groupe, la salle ou la matière et l'instance sont détectés automatiquement."}
                </p>
              )}
            </section>

            {form.rolling.value && (
              <section aria-labelledby="days-h">
                <h3 id="days-h">Période glissante</h3>
                <div class="days2">
                  {daysField("past", "Jours passés", form.pastDays)}
                  {daysField("future", "Jours à venir", form.futureDays)}
                </div>
                {daysError && <FieldError id="days-err">{daysError}</FieldError>}
              </section>
            )}

            <section>
              <label class="lbl-s" for="cal-name">
                Nom du calendrier
              </label>
              <input
                id="cal-name"
                value={form.calendarName.value}
                onInput={(e) => (form.calendarName.value = e.currentTarget.value)}
                class="in"
                type="text"
                maxLength={100}
                autocomplete="off"
                placeholder={`Par défaut : ${form.picked.value?.label ?? "le nom de ta recherche"}`}
              />
            </section>

            <ColorOptions form={form} />
          </div>
        </div>
      </div>
    </div>
  );
}
