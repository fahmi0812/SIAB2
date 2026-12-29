import { describe, expect, it } from 'vitest';
import indexHtml from '../../index.html?raw';
import tailwindConfig from '../../tailwind.config.ts?raw';
import stylesCss from '../styles.css?raw';
import tokensCss from './man1-tokens.css?raw';

function stripCssComments(source: string): string {
  return source.replace(/\/\*[\s\S]*?\*\//g, '');
}

const cssFiles = [
  { name: 'man1-tokens.css', content: stripCssComments(tokensCss) },
  { name: 'styles.css', content: stripCssComments(stylesCss) }
];

describe('MAN 1 Rokan Hulu SIAB2 Design System Regression Guard', () => {
  it('contains zero backdrop-filter declarations across tokens and styles', () => {
    for (const file of cssFiles) {
      expect(file.content, `${file.name} must not use backdrop-filter`).not.toMatch(/backdrop-filter\s*:/i);
    }
  });

  it('contains zero non-none box-shadow declarations across tokens, styles, and tailwind config', () => {
    const nonNoneBoxShadow = /box-shadow\s*:\s*(?!none\b)[^;}\n]+/gi;
    for (const file of cssFiles) {
      expect(file.content.match(nonNoneBoxShadow) ?? [], `${file.name} must not declare non-none box-shadow`).toEqual([]);
    }
    expect(tailwindConfig, 'tailwind.config.ts must not define custom boxShadow utilities').not.toMatch(/\bboxShadow\s*:/);
  });

  it('contains zero color-mix() declarations across tokens and styles', () => {
    for (const file of cssFiles) {
      expect(file.content, `${file.name} must not use color-mix()`).not.toMatch(/color-mix\s*\(/i);
    }
  });

  it('contains zero infinite CSS animations across tokens, styles, and tailwind config', () => {
    const infiniteAnimation = /(?:animation(?:-iteration-count)?\s*:[^;}\n]*\binfinite\b)/gi;
    for (const file of cssFiles) {
      expect(file.content.match(infiniteAnimation) ?? [], `${file.name} must not use infinite animations`).toEqual([]);
    }
    expect(tailwindConfig, 'tailwind.config.ts must not configure infinite animations').not.toMatch(/\binfinite\b/i);
  });

  it('contains zero external font CDNs across CSS and index.html', () => {
    const externalFontCdn = /fonts\.googleapis\.com|fonts\.gstatic\.com|use\.typekit\.net|fonts\.bunny\.net|cdn\.jsdelivr\.net\/npm\/@fontsource/i;
    for (const file of cssFiles) {
      expect(file.content, `${file.name} must not import external font CDNs`).not.toMatch(externalFontCdn);
    }
    expect(indexHtml, 'index.html must not load external font CDNs').not.toMatch(externalFontCdn);
  });

  it('contains zero legacy steel-blue (#89AACC / #4E85BF) overrides', () => {
    const steelBlue = /#89aacc|#4e85bf/i;
    for (const file of cssFiles) {
      expect(file.content, `${file.name} must not contain steel-blue overrides`).not.toMatch(steelBlue);
    }
    expect(tailwindConfig, 'tailwind.config.ts must not contain steel-blue overrides').not.toMatch(steelBlue);
  });

  it('contains zero border-left 3px/4px side-tabs on rounded boxes', () => {
    const sideTabBorder = /border-left(?:-width)?\s*:\s*(?:3|4)px\b/gi;
    for (const file of cssFiles) {
      expect(file.content.match(sideTabBorder) ?? [], `${file.name} must not use border-left 3px/4px side-tabs`).toEqual([]);
    }
    expect(stylesCss, 'styles.css must not use .nav-item.active::before side-tab stripe').not.toMatch(/\.nav-item\.active::before\s*\{/);
  });

  it('includes jsx in tailwind.config.ts content globs', () => {
    expect(tailwindConfig).toMatch(/content\s*:\s*\[[^\]]*jsx[^\]]*\]/);
  });

  it('defines pure-CSS .icon-moon and .icon-sun theme swap rules in man1-tokens.css', () => {
    expect(tokensCss).toMatch(/\.icon-sun\s*\{[^}]*display\s*:\s*none/i);
    expect(tokensCss).toMatch(/\.icon-moon\s*\{[^}]*display\s*:\s*block/i);
    expect(tokensCss).toMatch(/html\[data-theme=["']dark["']\]\s+\.icon-sun\s*\{[^}]*display\s*:\s*block/i);
    expect(tokensCss).toMatch(/html\[data-theme=["']dark["']\]\s+\.icon-moon\s*\{[^}]*display\s*:\s*none/i);
  });
});
