// result: Error: n2|Error: sa|Error: o2|Error: oa|undefined|Error: k2
// A call of a value of an intersection of function types (overloads,
// INT-073, I-249), through the part whose signature the call resolves
// to; with an object part, an interface's call signature beside a
// function type, and through `?.`. (A value of such a type is a function
// that takes every part's arguments: here one that throws.)
interface StrFn { (x: string): string }
type F = ((x: number) => number) & ((x: string) => string);
type O = ((x: number) => number) & { tag?: 1 } & ((x: string) => string);
type K = ((x: number) => number) & StrFn;
function attempt(f: () => unknown): string { try { return String(f()); } catch (e) { return String(e); } }
function main(): string {
  // (PRF-020, D-933) `thrower`'s result is declared at the tagged type, so
  // that `o` (at `O`, whose `tag` is optional) is given a value that declares
  // `tag` (`optional-member-width`).
  const thrower = (p: string): ((x: number | string) => never) & { tag?: 1 } => (x: number | string): never => { throw new Error(p + String(x)); };
  const f: F = thrower("n");
  const g: F = thrower("s");
  const o: O = thrower("o");
  const holder: { k?: F } = {};
  const k: K = thrower("k");
  return [
    attempt(() => f(2)),
    attempt(() => g("a")),
    attempt(() => o(2)),
    attempt(() => o("a")),
    attempt(() => holder.k?.(2)),
    attempt(() => k(2)),
  ].join("|");
}
