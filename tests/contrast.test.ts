import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

function colours(css: string, selector: string): Record<string, string> {
  const start = css.indexOf(`${selector} {`);
  assert.ok(start >= 0, `${selector} is in the styles`);
  const block = css.slice(start, css.indexOf("}", start));
  return Object.fromEntries([...block.matchAll(/--([\w-]+): (#[0-9a-f]{6});/g)].map((match) => [match[1], match[2]]));
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((at) => {
    const part = parseInt(hex.slice(at, at + 2), 16) / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light + 0.05) / (dark + 0.05);
}

for (const [theme, selector] of [["light", ":root"], ["dark", ':root[data-theme="dark"]']]) {
  test(`the ${theme} theme meets WCAG AA contrast`, () => {
    const colour = colours(read("../src/style.css"), selector);
    for (const behind of ["bg", "surface"]) {
      for (const [names, least] of [[["text", "muted", "accent", "danger"], 4.5], [["edge", "focus"], 3]] as const) {
        for (const name of names) {
          const ratio = contrast(colour[name], colour[behind]);
          assert.ok(ratio >= least, `${name} on ${behind} is ${ratio.toFixed(2)}, below ${least}`);
        }
      }
    }
  });
}

test("the report's colours meet WCAG AA contrast, in the PDF too", () => {
  const css = read("../crates/report/src/report.css");
  const light = colours(css, ":root");
  const dark = colours(css.slice(css.indexOf("prefers-color-scheme: dark")), ":root");
  for (const [theme, colour] of Object.entries({ light, dark })) {
    for (const behind of ["bg", "surface"]) {
      for (const name of ["text", "muted", "good", "caution", "bad"]) {
        const ratio = contrast(colour[name], colour[behind]);
        assert.ok(ratio >= 4.5, `${name} on ${behind} is ${ratio.toFixed(2)} in the ${theme} theme`);
      }
    }
  }
  const pdf = read("../crates/report/src/report.typ");
  for (const name of ["text", "muted", "surface", "good", "caution", "bad"]) {
    assert.ok(pdf.includes(`"${light[name]}"`), `the PDF uses the light theme's ${name}`);
  }
});
