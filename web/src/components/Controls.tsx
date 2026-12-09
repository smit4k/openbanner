import type { CSSProperties, ReactNode } from "react";
import type { MaterialPreset } from "../types";

export interface ChoiceOption<T extends string> {
  value: T;
  label: string;
}

interface ChoiceGroupProps<T extends string> {
  label: string;
  value: T;
  options: ChoiceOption<T>[];
  onChange: (value: T) => void;
  variant?: "tiles" | "segmented";
}

export function ChoiceGroup<T extends string>({
  label,
  value,
  options,
  onChange,
  variant = "tiles",
}: ChoiceGroupProps<T>) {
  return (
    <div
      className={`choice-group ${variant === "segmented" ? "choice-group-segmented" : ""}`}
      role="group"
      aria-label={label}
    >
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          className={`choice-option ${value === option.value ? "selected" : ""}`}
          aria-pressed={value === option.value}
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

const MATERIAL_LABELS: Record<MaterialPreset, string> = {
  glossy_plastic: "Glossy plastic",
  liquid_chrome: "Silver chrome",
  gold: "24K gold",
  rose_gold: "Rose gold",
  obsidian: "Obsidian",
  custom_chrome: "Match logo",
};

const MATERIAL_OPTIONS: {
  value: Exclude<MaterialPreset, "custom_chrome">;
  label: string;
  swatch: string;
}[] = [
  { value: "glossy_plastic", label: MATERIAL_LABELS.glossy_plastic, swatch: "plastic" },
  { value: "liquid_chrome", label: MATERIAL_LABELS.liquid_chrome, swatch: "chrome" },
  { value: "gold", label: MATERIAL_LABELS.gold, swatch: "gold" },
  { value: "rose_gold", label: MATERIAL_LABELS.rose_gold, swatch: "rose-gold" },
  { value: "obsidian", label: MATERIAL_LABELS.obsidian, swatch: "obsidian" },
];

export function MaterialPicker({
  value,
  matchColor,
  onChange,
}: {
  value: MaterialPreset;
  matchColor: string;
  onChange: (value: MaterialPreset) => void;
}) {
  return (
    <div className="material-picker" role="group" aria-label="Material">
      <div className="material-selection">
        <span className="material-selection-name">{MATERIAL_LABELS[value]}</span>
        {value === "glossy_plastic" && (
          <span className="material-default-badge">Default</span>
        )}
      </div>
      <div className="material-swatch-grid">
        {MATERIAL_OPTIONS.map((material) => (
          <button
            key={material.value}
            type="button"
            className={`material-option ${value === material.value ? "selected" : ""}`}
            aria-label={material.label}
            aria-pressed={value === material.value}
            title={material.label}
            onClick={() => onChange(material.value)}
          >
            <span
              className={`material-swatch material-swatch-${material.swatch}`}
              aria-hidden="true"
            />
          </button>
        ))}
      </div>
      <button
        type="button"
        className={`match-logo-option ${value === "custom_chrome" ? "selected" : ""}`}
        aria-pressed={value === "custom_chrome"}
        onClick={() => onChange("custom_chrome")}
      >
        <span
          className="match-logo-swatch"
          style={{ backgroundColor: matchColor }}
          aria-hidden="true"
        />
        <span>Match logo</span>
      </button>
    </div>
  );
}

interface SliderInputProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  onChange: (value: number) => void;
  formatValue?: (value: number) => string;
  className?: string;
}

export function SliderInput({
  label,
  value,
  min,
  max,
  step,
  onChange,
  formatValue,
  className = "",
}: SliderInputProps) {
  const progress =
    max === min ? 0 : ((Math.min(max, Math.max(min, value)) - min) / (max - min)) * 100;
  const style = { "--range-progress": `${progress}%` } as CSSProperties & {
    "--range-progress": string;
  };

  return (
    <input
      className={`slider-input ${className}`}
      type="range"
      min={min}
      max={max}
      step={step}
      value={value}
      aria-label={label}
      aria-valuetext={formatValue?.(value)}
      style={style}
      onChange={(event) => onChange(parseFloat(event.target.value))}
    />
  );
}

interface SliderControlProps extends Omit<SliderInputProps, "className"> {
  formatValue: (value: number) => string;
}

export function SliderControl({
  label,
  value,
  min,
  max,
  step,
  formatValue,
  onChange,
}: SliderControlProps) {
  return (
    <label className="control-row">
      <span className="control-label">
        <span>{label}</span>
        <span className="control-val">{formatValue(value)}</span>
      </span>
      <SliderInput
        label={label}
        value={value}
        min={min}
        max={max}
        step={step}
        formatValue={formatValue}
        onChange={onChange}
      />
    </label>
  );
}

export function SettingsSection({
  title,
  children,
}: {
  title: string;
  children: ReactNode;
}) {
  return (
    <section className="section">
      <h2 className="section-title">{title}</h2>
      {children}
    </section>
  );
}
