import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

function toKatakana(value: string) {
  return value.replaceAll(/[\u3041-\u3096]/g, (char) =>
    String.fromCharCode(char.charCodeAt(0) + 0x60),
  );
}

export function normalizeSearchText(value: string) {
  return toKatakana(value.normalize("NFKC")).trim().toLowerCase();
}
