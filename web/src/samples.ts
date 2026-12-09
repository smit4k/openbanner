export interface SampleLogo {
  id: string;
  label: string;
  svg: string;
}

export const SAMPLE_LOGOS: SampleLogo[] = [
  {
    id: "star",
    label: "Y2K Star",
    svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">
      <path fill="#ffffff" d="M128 16 L154 96 L238 98 L170 148 L194 230 L128 182 L62 230 L86 148 L18 98 L102 96 Z"/>
    </svg>`,
  },
  {
    id: "bolt",
    label: "Bolt",
    svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">
      <path fill="#38bdf8" d="M148 16 L46 144 H122 L106 240 L210 108 H134 Z"/>
    </svg>`,
  },
  {
    id: "ring",
    label: "Orbit Ring",
    svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">
      <path fill="#f43f5e" fill-rule="evenodd" d="M128 24 A104 104 0 1 0 128 232 A104 104 0 1 0 128 24 Z M128 68 A60 60 0 1 1 128 188 A60 60 0 1 1 128 68 Z"/>
    </svg>`,
  },
];
