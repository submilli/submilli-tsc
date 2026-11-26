// result: 0
// A `?.` call of a member that some values of the receiver have as a
// method and others hold in a field (INT-073, I-349): a string is a value
// of `{ at?: F }` (its `at` is a method, never absent), an object holds a
// function there or none, an array its built-in (called on the array);
// where no function is held the `?.` gives `undefined` and evaluates no
// argument. Through a union with a primitive, after another `?.`, of a
// receiver an earlier `?.` tests and of a field that may hold `null` too.
type H = { at?: (i: number) => unknown };
let evaluated = 0;
function arg(): number { evaluated++; return 1; }
function count(): number { return evaluated; }
function t(h: H): unknown { return h.at?.(arg()); }
function u(h: string | { at?: (i: number) => unknown }): unknown { return h.at?.(1); }
function v(x: { h: H } | undefined): unknown { return x?.h.at?.(2); }
function w(h: { at?: ((i: number) => unknown) | null }): unknown { return h.at?.(0); }
function n(h: number | { toFixed?: (d: number) => string }): unknown { return h.toFixed?.(2); }
function r(h: H | undefined): unknown { return h?.at?.(1); }
function q(x: { h?: H } | undefined): unknown { return x?.h?.at?.(arg()); }
function g<F extends ((i: number) => unknown) | null>(h: string | { at: F }): unknown { return h.at?.(1); }
function main(): number {
  if (t({}) !== undefined || count() !== 0) return 1;
  if (t("abc") !== "b" || count() !== 1) return 2;
  if (t({ at: (i: number) => i * 5 }) !== 5 || count() !== 2) return 3;
  if (t([7, 8]) !== 8) return 4;
  if (u("xy") !== "y" || u({}) !== undefined || u({ at: (i: number) => i + 1 }) !== 2) return 5;
  if (v(undefined) !== undefined || v({ h: "xyz" }) !== "z" || v({ h: {} }) !== undefined) return 6;
  if (w({ at: null }) !== undefined || w("q") !== "q" || w({ at: (i: number) => i - 1 }) !== -1) return 7;
  if (n(1.5) !== "1.50" || n({}) !== undefined || n({ toFixed: (d: number) => "d" + d }) !== "d2") return 8;
  if (r(undefined) !== undefined || r("xyz") !== "y" || r({}) !== undefined || r({ at: (i: number) => i }) !== 1) return 9;
  const before = count();
  if (q(undefined) !== undefined || q({}) !== undefined || q({ h: {} }) !== undefined || count() !== before) return 10;
  if (q({ h: "pq" }) !== "q" || count() !== before + 1) return 11;
  if (g("xy") !== "y" || g({ at: null }) !== undefined || g({ at: (i: number) => i * 3 }) !== 3) return 12;
  return 0;
}
