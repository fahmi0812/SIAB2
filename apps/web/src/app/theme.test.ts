import { afterEach, describe, expect, it, vi } from 'vitest';
import { getInitialTheme, THEME_STORAGE_KEY } from './theme';

function mockStorage(initial: Record<string, string> = {}) {
  const map = new Map<string, string>(Object.entries(initial));
  const storage = {
    getItem: vi.fn((key: string) => map.get(key) ?? null),
    setItem: vi.fn((key: string, value: string) => map.set(key, String(value))),
    removeItem: vi.fn((key: string) => map.delete(key)),
    clear: vi.fn(() => map.clear())
  };
  Object.defineProperty(window, 'localStorage', { value: storage, configurable: true });
  return storage;
}

function mockPrefersDark(matches: boolean) {
  Object.defineProperty(window, 'matchMedia', {
    configurable: true,
    value: vi.fn((query: string) => ({
      matches: query === '(prefers-color-scheme: dark)' ? matches : false,
      media: query,
      onchange: null,
      addListener: vi.fn(),
      removeListener: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      dispatchEvent: vi.fn()
    }))
  });
}

afterEach(() => {
  document.documentElement.setAttribute('data-theme', 'light');
  vi.restoreAllMocks();
});

describe('getInitialTheme OS preference & explicit override', () => {
  it('follows OS prefers-color-scheme: dark when localStorage has no saved preference', () => {
    mockStorage();
    document.documentElement.setAttribute('data-theme', 'light');
    mockPrefersDark(true);

    expect(getInitialTheme()).toBe('dark');
  });

  it('defaults to light when localStorage is empty and OS prefers light', () => {
    mockStorage();
    document.documentElement.setAttribute('data-theme', 'light');
    mockPrefersDark(false);

    expect(getInitialTheme()).toBe('light');
  });

  it('honors explicit light override in localStorage even when OS prefers dark', () => {
    mockStorage({ [THEME_STORAGE_KEY]: 'light' });
    mockPrefersDark(true);

    expect(getInitialTheme()).toBe('light');
  });

  it('honors explicit dark override in localStorage even when OS prefers light', () => {
    mockStorage({ [THEME_STORAGE_KEY]: 'dark' });
    mockPrefersDark(false);

    expect(getInitialTheme()).toBe('dark');
  });
});
