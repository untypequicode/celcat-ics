import { useSignal } from "@preact/signals";
import { useEffect, useRef } from "preact/hooks";
import { dayLong, dayMonth } from "../../lib/dates.ts";
import { ticks, type Day } from "../../lib/stats.ts";

export interface Series {
  label: string;
  value: (d: Day) => number;
  /** Rang de la couleur (`--serie-1`, `--serie-2`). */
  color: 1 | 2;
}

interface Props {
  title: string;
  note?: string;
  days: Day[];
  series: Series[];
  kind: "line" | "bars";
}

const HEIGHT = 200;
const PAD = { top: 14, right: 40, bottom: 26, left: 44 };
const number = new Intl.NumberFormat("fr-FR");

/** Courbe ou colonnes par jour, avec lecture au survol, au doigt et aux flèches du clavier. */
export default function TimeChart({ title, note, days, series, kind }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const width = useSignal(640);
  const at = useSignal<number | null>(null);

  useEffect(() => {
    const observer = new ResizeObserver(([entry]) => {
      if (entry) width.value = Math.max(260, entry.contentRect.width);
    });
    observer.observe(box.current!);
    return () => observer.disconnect();
  }, []);

  const max = Math.max(0, ...days.flatMap((d) => series.map((s) => s.value(d))));
  const scale = ticks(max);
  const top = scale[scale.length - 1]!;
  const innerW = width.value - PAD.left - PAD.right;
  const innerH = HEIGHT - PAD.top - PAD.bottom;
  const band = innerW / days.length;
  const x = (i: number) => PAD.left + band * (i + 0.5);
  const y = (v: number) => PAD.top + innerH * (1 - v / top);
  const barW = Math.min(24, Math.max(1, band - 2));

  /** Colonne au sommet arrondi, droite sur la ligne de base. */
  function bar(i: number, v: number) {
    const [left, base, up] = [x(i) - barW / 2, y(0), y(v)];
    const r = Math.min(4, barW / 2, base - up);
    return `M${left},${base}V${up + r}q0,${-r} ${r},${-r}h${barW - 2 * r}q${r},0 ${r},${r}V${base}z`;
  }

  const labelEvery = Math.max(1, Math.ceil(days.length / Math.max(2, Math.floor(innerW / 90))));
  const index = at.value === null ? null : Math.min(at.value, days.length - 1);
  const day = index === null ? null : days[index]!;

  const point = (e: PointerEvent) => {
    const left = box.current!.getBoundingClientRect().left;
    const i = Math.floor((e.clientX - left - PAD.left) / band);
    at.value = Math.max(0, Math.min(days.length - 1, i));
  };
  const key = (e: KeyboardEvent) => {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (e.key === "Escape") at.value = null;
    if (!step) return;
    e.preventDefault();
    at.value = Math.max(0, Math.min(days.length - 1, (index ?? days.length) + step));
  };

  return (
    <figure class="chart">
      <figcaption>
        <h3>{title}</h3>
        {note && <p class="hint">{note}</p>}
        {series.length > 1 && (
          <ul class="keys">
            {series.map((s) => (
              <li key={s.label}>
                <i class={`key key-${s.color}`} />
                {s.label}
              </li>
            ))}
          </ul>
        )}
      </figcaption>
      <div
        ref={box}
        class="plot"
        tabIndex={0}
        role="img"
        aria-label={`${title}. Flèches gauche et droite pour lire chaque jour ; valeurs aussi dans le tableau par jour.`}
        onPointerMove={point}
        onPointerDown={point}
        // Au doigt, la bulle reste affichée une fois le doigt levé.
        onPointerLeave={(e) => e.pointerType === "mouse" && (at.value = null)}
        onKeyDown={key}
        onBlur={() => (at.value = null)}
      >
        <svg width={width.value} height={HEIGHT} aria-hidden="true">
          {scale.map((v) => (
            <g key={v}>
              <line class="grid" x1={PAD.left} x2={width.value - PAD.right} y1={y(v)} y2={y(v)} />
              <text class="tick" x={PAD.left - 8} y={y(v) + 4} text-anchor="end">
                {number.format(v)}
              </text>
            </g>
          ))}
          {days.map(
            (d, i) =>
              (days.length - 1 - i) % labelEvery === 0 && (
                <text
                  key={d.date}
                  class="tick"
                  x={x(i)}
                  y={HEIGHT - 6}
                  text-anchor="middle"
                >
                  {dayMonth(d.date)}
                </text>
              ),
          )}
          {index !== null && (
            <line class="cross" x1={x(index)} x2={x(index)} y1={PAD.top} y2={y(0)} />
          )}
          {series.map((s) => {
            if (kind === "bars")
              return days.map((d, i) => {
                const v = s.value(d);
                return v > 0 && <path key={d.date} class={`bar fill-${s.color}`} d={bar(i, v)} />;
              });
            const dot = index ?? days.length - 1;
            return (
              <g key={s.label}>
                <polyline
                  class={`line stroke-${s.color}`}
                  points={days.map((d, i) => `${x(i)},${y(s.value(d))}`).join(" ")}
                />
                <circle
                  class={`dot fill-${s.color}`}
                  cx={x(dot)}
                  cy={y(s.value(days[dot]!))}
                  r="5"
                />
              </g>
            );
          })}
        </svg>
        {day && (
          <div
            class="tip"
            role="status"
            style={{
              left: `${Math.min(Math.max(x(index!), 90), width.value - 90)}px`,
            }}
          >
            <span class="tip-d">{dayLong(day.date)}</span>
            {series.map((s) => (
              <span key={s.label} class="tip-r">
                {series.length > 1 && <i class={`key key-${s.color}`} />}
                <b>{number.format(s.value(day))}</b> {s.label.toLowerCase()}
              </span>
            ))}
          </div>
        )}
      </div>
    </figure>
  );
}
