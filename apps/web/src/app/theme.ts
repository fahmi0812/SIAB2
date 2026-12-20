import { useCallback, useEffect, useState } from 'react';

export type ThemeMode = 'light' | 'dark';

export const THEME_STORAGE_KEY = 'siab2_theme';
export const THEME_CHANGE_EVENT = 'siab:theme-change';

const THEME_META_COLOR: Record<ThemeMode, string> = {
  light: '#F7F7F7',
  dark: '#0F1F10'
};

export function getInitialTheme(): ThemeMode {
  if (typeof window === 'undefined') return 'light';
  try {
    const saved = window.localStorage?.getItem(THEME_STORAGE_KEY);
    if (saved === 'dark') return 'dark';
    if (saved === 'light') return 'light';
  } catch {
    // Ignore storage restrictions (private mode, sandboxed iframe, etc.)
  }
  if (typeof window.matchMedia === 'function' && window.matchMedia('(prefers-color-scheme: dark)').matches) {
    return 'dark';
  }
  const attr = document.documentElement?.getAttribute('data-theme');
  return attr === 'dark' ? 'dark' : 'light';
}

export function applyTheme(theme: ThemeMode, persist = true): ThemeMode {
  const next: ThemeMode = theme === 'dark' ? 'dark' : 'light';
  if (typeof document !== 'undefined') {
    document.documentElement.dataset.theme = next;
    document.documentElement.setAttribute('data-theme', next);
    const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
    if (meta) meta.setAttribute('content', THEME_META_COLOR[next]);
  }
  if (persist && typeof window !== 'undefined') {
    try {
      window.localStorage?.setItem(THEME_STORAGE_KEY, next);
    } catch {
      // Ignore storage write errors
    }
  }
  if (typeof window !== 'undefined') {
    window.dispatchEvent(new CustomEvent(THEME_CHANGE_EVENT, { detail: { theme: next } }));
  }
  return next;
}

export function useTheme() {
  const [theme, setThemeState] = useState<ThemeMode>(() => getInitialTheme());

  useEffect(() => {
    const initial = getInitialTheme();
    setThemeState(initial);
    if (typeof document !== 'undefined') {
      document.documentElement.dataset.theme = initial;
      document.documentElement.setAttribute('data-theme', initial);
      const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
      if (meta) meta.setAttribute('content', THEME_META_COLOR[initial]);
    }
  }, []);

  useEffect(() => {
    if (typeof window === 'undefined') return undefined;
    const onThemeChange = (event: Event) => {
      const detail = (event as CustomEvent<{ theme?: ThemeMode }>).detail;
      if (detail?.theme === 'dark' || detail?.theme === 'light') {
        setThemeState(detail.theme);
      }
    };
    const onStorage = (event: StorageEvent) => {
      if (event.key === THEME_STORAGE_KEY) {
        const next: ThemeMode = event.newValue === 'dark' ? 'dark' : 'light';
        applyTheme(next, false);
        setThemeState(next);
      }
    };
    window.addEventListener(THEME_CHANGE_EVENT, onThemeChange);
    window.addEventListener('storage', onStorage);
    return () => {
      window.removeEventListener(THEME_CHANGE_EVENT, onThemeChange);
      window.removeEventListener('storage', onStorage);
    };
  }, []);

  const setTheme = useCallback((next: ThemeMode) => {
    const applied = applyTheme(next, true);
    setThemeState(applied);
  }, []);

  const toggleTheme = useCallback(() => {
    setThemeState((current) => {
      const next: ThemeMode = current === 'dark' ? 'light' : 'dark';
      applyTheme(next, true);
      return next;
    });
  }, []);

  return { theme, setTheme, toggleTheme };
}
