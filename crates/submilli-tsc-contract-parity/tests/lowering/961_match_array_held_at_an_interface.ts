// result: 1 12 1
// A match array held at an interface it is assignable to (INT-009, found in
// upstream's curated package `@submilli/google-sheets`; row
// `match-array-carrier`): TypeScript relates
// `RegExpExecArray` to `Patch`, whose members are all optional and share
// `index` (no weak-type error), so a value of `Patch` may be a match array,
// and the interface's runtime test admits the host's match array (I-110).
// JavaScript reads the array's `index` through `Patch`. The engine at the
// pin fails in codegen: its test of a match-array carrier reads the members
// of `RegExpExecArray`'s own test (`groups`) from the interface's test
// (I-307, SUB-2466, fixed upstream after the pin).
interface Patch {
  index?: number;
  title?: string;
}
function main(): string {
  const m = /(\d+)/.exec("a12");
  const u: unknown = m;
  const p = u as Patch;
  // (PRF-020, D-933) a cast, not an annotation: a match array declares no
  // `title`, which `Patch`'s optional member asks of a value held at it
  // (`optional-member-width`).
  const q = (m === null ? {} : m) as Patch;
  return `${p.index} ${m === null ? "" : m[0]} ${q.index}`;
}
