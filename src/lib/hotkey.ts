export type Modifier = "shift" | "control" | "alt" | "super";
export type StandaloneModifier = "ControlRight" | "AltRight" | "ShiftRight";

export const DEFAULT_HOTKEY = "control+alt+Space";

export interface StandaloneInfo {
  code: StandaloneModifier;
  label: string;
}

/** Right-side modifier keys that can be used on their own as a hold-to-talk hotkey. */
export const STANDALONE_MODIFIERS: Record<StandaloneModifier, StandaloneInfo> = {
  ControlRight: { code: "ControlRight", label: "Ctrl راست" },
  AltRight: { code: "AltRight", label: "Alt راست" },
  ShiftRight: { code: "ShiftRight", label: "Shift راست" },
};

export function isStandaloneCode(code: string): code is StandaloneModifier {
  return code === "ControlRight" || code === "AltRight" || code === "ShiftRight";
}

/** Persian label for a right-side modifier code, or null when the code is not standalone. */
export function standaloneLabel(code: string): string | null {
  return isStandaloneCode(code) ? STANDALONE_MODIFIERS[code].label : null;
}

/** Returns the standalone modifier info when the accelerator is a single right-side key. */
export function standaloneInfo(accelerator: string | null | undefined): StandaloneInfo | null {
  if (!accelerator) return null;
  const trimmed = accelerator.trim();
  return trimmed in STANDALONE_MODIFIERS
    ? STANDALONE_MODIFIERS[trimmed as StandaloneModifier]
    : null;
}

export interface ParsedHotkey {
  mods: Modifier[];
  key: string;
  canonical: string;
}

const MOD_ALIASES: Record<string, Modifier> = {
  shift: "shift",
  control: "control",
  ctrl: "control",
  alt: "alt",
  option: "alt",
  super: "super",
  meta: "super",
  command: "super",
  cmd: "super",
};

/** Modifier order used by global-hotkey's canonical `to_string()`. */
const CANONICAL_MOD_ORDER: Modifier[] = ["shift", "control", "alt", "super"];

const MOD_LABELS: Record<Modifier, string> = {
  control: "Ctrl",
  alt: "Alt",
  shift: "Shift",
  super: "Super",
};

const KEY_LABELS: Record<string, string> = {
  Space: "Space",
  Enter: "Enter",
  Tab: "Tab",
  Backspace: "Backspace",
  Delete: "Del",
  Insert: "Ins",
  Home: "Home",
  End: "End",
  PageUp: "PgUp",
  PageDown: "PgDn",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  PrintScreen: "PrtSc",
  ScrollLock: "ScrLk",
  Pause: "Pause",
  CapsLock: "Caps",
  NumLock: "Num",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Backquote: "`",
  Comma: ",",
  Period: ".",
  Slash: "/",
  NumpadAdd: "Num +",
  NumpadSubtract: "Num −",
  NumpadMultiply: "Num ×",
  NumpadDivide: "Num ÷",
  NumpadDecimal: "Num .",
  NumpadEnter: "Num Enter",
  NumpadEqual: "Num =",
};

export function parseAccelerator(accelerator: string | null | undefined): ParsedHotkey | null {
  if (!accelerator || standaloneInfo(accelerator)) return null;
  const tokens = accelerator
    .split("+")
    .map((token) => token.trim())
    .filter(Boolean);
  if (tokens.length === 0) return null;

  const mods: Modifier[] = [];
  let key = "";
  for (const token of tokens) {
    const mod = MOD_ALIASES[token.toLowerCase()];
    if (mod) {
      if (!mods.includes(mod)) mods.push(mod);
    } else if (!key) {
      key = token;
    }
  }
  if (!key) return null;
  return { mods, key, canonical: accelerator };
}

export function modLabel(mod: Modifier): string {
  return MOD_LABELS[mod];
}

export function keyLabel(key: string): string {
  if (KEY_LABELS[key]) return KEY_LABELS[key];
  if (/^Key[A-Z]$/.test(key)) return key.slice(3);
  if (/^Digit[0-9]$/.test(key)) return key.slice(5);
  if (/^Numpad[0-9]$/.test(key)) return `Num ${key.slice(6)}`;
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(key)) return key;
  return key;
}

/** Keycaps in display order: modifiers then the main key, or a single right-side modifier. */
export function hotkeyKeycaps(accelerator: string | null | undefined): string[] {
  const standalone = standaloneInfo(accelerator);
  if (standalone) return [standalone.label];
  const parsed = parseAccelerator(accelerator);
  if (!parsed) return [];
  // Present modifiers in a familiar reading order while keeping the main key last.
  const order: Modifier[] = ["control", "alt", "shift", "super"];
  const mods = order.filter((mod) => parsed.mods.includes(mod)).map(modLabel);
  return [...mods, keyLabel(parsed.key)];
}

export function buildAccelerator(mods: Iterable<Modifier>, key: string): string {
  const set = new Set(mods);
  const parts: string[] = CANONICAL_MOD_ORDER.filter((mod) => set.has(mod));
  parts.push(key);
  return parts.join("+");
}

export function modifiersFromEvent(event: KeyboardEvent): Modifier[] {
  const mods: Modifier[] = [];
  if (event.shiftKey) mods.push("shift");
  if (event.ctrlKey) mods.push("control");
  if (event.altKey) mods.push("alt");
  if (event.metaKey) mods.push("super");
  return mods;
}

export function isModifierCode(code: string): boolean {
  return /^(Shift|Control|Alt|Meta|OS)(Left|Right)$/.test(code);
}

const NAMED_CODES = new Set([
  "Space",
  "Enter",
  "Tab",
  "Backspace",
  "Delete",
  "Insert",
  "Home",
  "End",
  "PageUp",
  "PageDown",
  "ArrowUp",
  "ArrowDown",
  "ArrowLeft",
  "ArrowRight",
  "PrintScreen",
  "ScrollLock",
  "Pause",
  "CapsLock",
  "NumLock",
  "Minus",
  "Equal",
  "BracketLeft",
  "BracketRight",
  "Backslash",
  "Semicolon",
  "Quote",
  "Backquote",
  "Comma",
  "Period",
  "Slash",
]);

const NUMPAD_CODES = new Set([
  "Numpad0",
  "Numpad1",
  "Numpad2",
  "Numpad3",
  "Numpad4",
  "Numpad5",
  "Numpad6",
  "Numpad7",
  "Numpad8",
  "Numpad9",
  "NumpadAdd",
  "NumpadSubtract",
  "NumpadMultiply",
  "NumpadDivide",
  "NumpadDecimal",
  "NumpadEnter",
  "NumpadEqual",
]);

/** Translate a DOM KeyboardEvent.code into a global-hotkey key token. */
export function keyTokenFromCode(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) return code;
  if (/^Digit[0-9]$/.test(code)) return code;
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
  if (NAMED_CODES.has(code)) return code;
  if (NUMPAD_CODES.has(code)) return code;
  return null;
}
