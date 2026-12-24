export const ACCENTS = {
  violet: "#6b5bff",
  blue: "#0f6cbd",
  green: "#1c8350",
  pink: "#d6337d",
  orange: "#bf540b",
} as const;

export type Accent = keyof typeof ACCENTS;
