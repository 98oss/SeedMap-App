export function load<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(`seedmap:${key}`);
    return raw ? { ...fallback, ...JSON.parse(raw) } : fallback;
  } catch {
    return fallback;
  }
}

export function loadArray<T>(key: string, fallback: T[]): T[] {
  try {
    const raw = localStorage.getItem(`seedmap:${key}`);
    const v = raw ? JSON.parse(raw) : null;
    return Array.isArray(v) ? v : fallback;
  } catch {
    return fallback;
  }
}

export function save(key: string, value: unknown) {
  try {
    localStorage.setItem(`seedmap:${key}`, JSON.stringify(value));
  } catch {
    /* storage full or unavailable: settings just won't persist */
  }
}
