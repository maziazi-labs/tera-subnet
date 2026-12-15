/*
 * The writing rules of `CONTRIBUTING.md` ("Writing") and FRONTEND_SPEC.md section 8, as code, so
 * that the scan CI runs and the test the developer runs locally are the same rule.
 *
 * The em dash and the banned phrases are written as escape sequences on purpose: the literal
 * characters must not appear anywhere under `web/`, or the scan would report itself.
 */

export const EM_DASH = '\u2014';

export const BANNED_PHRASES: readonly string[] = [
  ['Finney', ' Testnet'].join(''),
  ['X-BT', '-'].join(''),
  ['rat', 'chet'].join(''),
  ['sql', 'glot'].join(''),
  ['Fast', 'API'].join(''),
  ['proven ', 'equivalent'].join(''),
  ['guar', 'anteed'].join(''),
];

export interface Violation {
  readonly file: string;
  readonly line: number;
  readonly rule: string;
  readonly match: string;
}

function lineNumber(content: string, index: number): number {
  let line = 1;
  for (let i = 0; i < index; i += 1) {
    if (content[i] === '\n') {
      line += 1;
    }
  }
  return line;
}

/** Every rule violation of one file. */
export function scanText(content: string, file: string): Violation[] {
  const violations: Violation[] = [];

  const dashIndex = content.indexOf(EM_DASH);
  if (dashIndex !== -1) {
    violations.push({
      file,
      line: lineNumber(content, dashIndex),
      rule: 'em dash in public text',
      match: EM_DASH,
    });
  }

  const haystack = content.toLowerCase();
  for (const phrase of BANNED_PHRASES) {
    const needle = phrase.toLowerCase();
    let index = haystack.indexOf(needle);
    while (index !== -1) {
      violations.push({
        file,
        line: lineNumber(content, index),
        rule: 'banned phrase in public text',
        match: phrase,
      });
      index = haystack.indexOf(needle, index + needle.length);
    }
  }

  return violations;
}
