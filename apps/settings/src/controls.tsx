import { useEffect, useId, useRef, useState, type ReactNode } from "react";

interface CardProps {
  /** Heading above the group, as macOS System Settings labels its groups. */
  title?: string;
  children: ReactNode;
}

export function Card({ title, children }: CardProps) {
  if (!title) return <section className="card">{children}</section>;
  return (
    <section className="card-group" aria-label={title}>
      <h2 className="card-title">{title}</h2>
      <div className="card">{children}</div>
    </section>
  );
}

interface FoldProps {
  title: string;
  /** What is inside, said while it is closed. */
  about?: readonly string[];
  children: ReactNode;
}

/**
 * Settings few people change, behind their name. They stay mounted, `inert`
 * while closed, so that the search can find them and open the group.
 */
export function Fold({ title, about, children }: FoldProps) {
  const [open, setOpen] = useState(false);
  const body = useId();
  return (
    <section className="fold" data-open={open} aria-label={title}>
      <button type="button" className="fold-head" aria-expanded={open} aria-controls={body} onClick={() => setOpen(!open)}>
        <span className="fold-text">
          <span className="fold-title">{title}</span>
          {about?.length ? <span className="fold-about">{about.join(", ")}</span> : null}
        </span>
        <svg viewBox="0 0 12 8" width="12" height="8" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M1.500 1.500 6 6l4.500-4.500" /></svg>
      </button>
      <div className="fold-body" id={body} inert={!open}><div className="fold-clip">{children}</div></div>
    </section>
  );
}

/** A hint longer than this is asked for instead of being always there. */
const SHORT = 58;

/** The long explanation of a setting, one press away. */
function Why({ label, text }: { label: string; text: string }) {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const bubble = useId();
  useEffect(() => {
    if (!open) return;
    const away = (event: Event) => {
      if (event instanceof KeyboardEvent ? event.key === "Escape" : !button.current?.parentElement?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", away);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", away);
    };
  }, [open]);
  return (
    <span className="why">
      <button type="button" ref={button} className="why-button" aria-expanded={open} aria-controls={bubble} aria-label={`${label}: ?`} onClick={() => setOpen(!open)}>?</button>
      <span className="why-bubble row-hint" id={bubble} role="note" hidden={!open}>{text}</span>
    </span>
  );
}

interface RowProps {
  label: string;
  hint?: string;
  icon?: ReactNode;
  stacked?: boolean;
  /** Says what has just happened: always in sight. */
  live?: boolean;
  children: ReactNode;
}

export function Row({ label, hint, icon, stacked, live, children }: RowProps) {
  const long = Boolean(hint) && !live && !stacked && hint!.length > SHORT;
  return (
    <div className={stacked ? "row row-stacked" : "row"}>
      {icon ? <span className="row-icon">{icon}</span> : null}
      <div className="row-text">
        {long ? <span className="row-line"><span className="row-label">{label}</span><Why label={label} text={hint!} /></span>
          : <span className="row-label">{label}</span>}
        {hint && !long ? <span className="row-hint">{hint}</span> : null}
      </div>
      <div className="row-control">{children}</div>
    </div>
  );
}

interface SubRowProps extends Omit<RowProps, "icon"> {
  /** Whether the option it depends on is on; the row folds away while it is off. */
  open: boolean;
  /** Optional visual preview shown above the row inside the collapsible sub-row. */
  preview?: ReactNode;
}

/**
 * An option that only makes sense while the row above it is on. It stays
 * mounted so it can fold open and shut, and is `inert` while folded so the
 * keyboard and screen readers skip it.
 */
export function SubRow({ open, preview, ...row }: SubRowProps) {
  return (
    <div className="row-sub" data-open={open} inert={!open}>
      <div className="row-sub-clip">
        {preview ? <div className="row-sub-preview">{preview}</div> : null}
        <Row {...row} />
      </div>
    </div>
  );
}

interface ToggleProps {
  /** Undefined while an inherited system value is still being read. */
  checked: boolean | undefined;
  label: string;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
}

export function Toggle({ checked, label, disabled = false, onChange }: ToggleProps) {
  const pending = checked === undefined;
  return (
    <button
      type="button"
      role={pending ? undefined : "switch"}
      aria-checked={checked}
      aria-label={label}
      aria-busy={pending || undefined}
      disabled={pending || disabled}
      className="toggle"
      onClick={() => { if (!pending && !disabled) onChange(!checked); }}
    >
      {pending ? <span className="toggle-pending" aria-hidden="true">…</span> : <span className="toggle-knob" />}
    </button>
  );
}

interface SliderProps {
  value: number;
  min: number;
  max: number;
  label: string;
  unit?: string;
  disabled?: boolean;
  onChange: (value: number) => void;
}

export function Slider({ value, min, max, label, unit = "px", disabled, onChange }: SliderProps) {
  const span = max - min;
  const ratio = span > 0 ? Math.min(1, Math.max(0, (value - min) / span)) : 0;
  const formatted = unit ? `${value} ${unit}` : String(value);
  const edge = ratio <= 0 ? "min" : ratio >= 1 ? "max" : undefined;
  return (
    <div className="slider">
      <div
        className="slider-track"
        data-edge={edge}
        style={{ "--ratio": ratio } as React.CSSProperties}
      >
        <span className="slider-fill" aria-hidden="true" />
        <span className="slider-handle" aria-hidden="true" />
        <input
          type="range"
          aria-label={label}
          min={min}
          max={max}
          value={value}
          aria-valuetext={formatted}
          disabled={disabled}
          onChange={(event) => onChange(Number(event.target.value))}
        />
      </div>
      <output className="slider-value" aria-hidden="true">{formatted}</output>
    </div>
  );
}

interface SelectProps<T extends string> {
  value: T;
  label: string;
  options: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
  disabled?: boolean;
  placeholder?: string;
}

/** Native popup and keyboard navigation, styled like the other Settings controls. */
export function Select<T extends string>({ value, label, options, onChange, disabled, placeholder }: SelectProps<T>) {
  return <span className="select-wrap">
    <select className="select-control" aria-label={label} value={value} disabled={disabled}
      onChange={(event) => onChange(event.target.value as T)}>
      {placeholder !== undefined ? <option value="" disabled>{placeholder}</option> : null}
      {options.map((option) => <option key={option.value} value={option.value} dir="auto">{option.label}</option>)}
    </select>
    <svg className="select-chevron" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true">
      <path d="m5 6.2 3-3 3 3M5 9.8l3 3 3-3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  </span>;
}

interface VisualChoicesProps<T extends string> {
  label: string;
  value: T;
  hideLabel?: boolean;
  /** Wrap into rows of this many; one row by default. */
  columns?: number;
  /** `hint` explains the choice in a tooltip, so the card can show only a picture. */
  options: readonly { value: T; label: string; preview: ReactNode; detail?: string; hint?: string }[];
  onChange: (value: T) => void;
  /** Optional replay for a choice that is already selected. */
  onReselect?: (value: T) => void;
}

/** Native radios provide arrow-key navigation without extra listeners or state. */
export function VisualChoices<T extends string>({ label, value, hideLabel, columns, options, onChange, onReselect }: VisualChoicesProps<T>) {
  const name = useId();
  return (
    <fieldset className="visual-setting">
      <legend className={hideLabel ? "sr-only" : "visual-legend"}>{label}</legend>
      <div className="visual-choices" style={{ gridTemplateColumns: `repeat(${columns ?? options.length}, minmax(0, 1fr))` }}>
        {options.map((option) => (
          <label className="visual-choice" key={option.value} title={option.hint}>
            <input type="radio" name={name} value={option.value} checked={value === option.value}
              onClick={() => { if (value === option.value) onReselect?.(option.value); }}
              onChange={() => onChange(option.value)} />
            <span className="visual-choice-body">
              <span className="visual-preview" aria-hidden="true">{option.preview}</span>
              <span className="visual-choice-label">{option.label}
                <span className="visual-check" aria-hidden="true">
                <svg viewBox="0 0 16 16" width="12" height="12"><path d="m4 8 2.5 2.5L12 5" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>
                </span>
              </span>
              {option.detail ? <span className="visual-choice-detail">{option.detail}</span> : null}
            </span>
          </label>
        ))}
      </div>
    </fieldset>
  );
}

interface SegmentedProps<T extends string> {
  value: T;
  label: string;
  options: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
}

export function Segmented<T extends string>({ value, label, options, onChange }: SegmentedProps<T>) {
  const name = useId();
  return (
    <div className="segmented" role="radiogroup" aria-label={label}>
      {options.map((option) => (
        <label key={option.value} className="segment">
          <input type="radio" className="sr-only" name={name} value={option.value}
            checked={option.value === value} onChange={() => onChange(option.value)} />
          <span>{option.label}</span>
        </label>
      ))}
    </div>
  );
}

interface FeatureTileProps {
  label: string;
  /** What it does, in a tooltip: the picture says the rest. */
  hint?: string;
  /** How it looks where it shows (the menu bar, the dock). */
  preview: ReactNode;
  checked: boolean;
  onChange: (checked: boolean) => void;
}

/** One option as a picture of what it adds: a switch (`role="switch"`), lit while on. */
export function FeatureTile({ label, hint, preview, checked, onChange }: FeatureTileProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      className="feature-tile"
      data-on={checked ? "" : undefined}
      title={hint}
      onClick={() => onChange(!checked)}
    >
      <span className="feature-preview" aria-hidden="true">{preview}</span>
      <span className="feature-label">
        <span className="feature-name">{label}</span>
        <span className="feature-switch" aria-hidden="true"><i /></span>
      </span>
    </button>
  );
}

interface FeatureTilesProps {
  label: string;
  hideLabel?: boolean;
  columns?: number;
  children: ReactNode;
}

/** On/off options as a grid of pictures: fewer words than a column of toggles. */
export function FeatureTiles({ label, hideLabel, columns = 3, children }: FeatureTilesProps) {
  return (
    <fieldset className="visual-setting">
      <legend className={hideLabel ? "sr-only" : "visual-legend"}>{label}</legend>
      <div className="feature-tiles" style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}>
        {children}
      </div>
    </fieldset>
  );
}
