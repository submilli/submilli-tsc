// result: 0
// A cast from `unknown` to an interface of fields whose values are not
// only objects (INT-023, D-200): the back end tests the value against the
// interface's runtime test, whose carriers name the primitives, the
// arrays, the byte arrays, the sets and maps and the host values that
// satisfy it (I-110: a `RegExp` at an interface of `source` and `flags`).
// (An interface of methods is refused at a cast: row `cast-targets`.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Sized { readonly length: number }
interface Pattern { readonly source: string; readonly flags: string }
interface Counted { readonly size: number }
function size(u: unknown): number {
  return (u as Sized).length;
}
function main(): number {
  check(size("abcd") === 4, 1);
  check(size([1, 2, 3]) === 3, 2);
  check(size({ length: 10 }) === 10, 3);
  check(size(Uint8Array.of(1, 2)) === 2, 4);
  const re: unknown = /ab/g;
  const pattern = re as Pattern;
  check(pattern.source === "ab" && pattern.flags === "g", 5);
  const set: unknown = new Set<string>(["k"]);
  check((set as Counted).size === 1, 6);
  const map: unknown = new Map<string, number>([["m", 1], ["n", 2]]);
  check((map as Counted).size === 2, 7);
  const match: unknown = "ab".match(/a/);
  check((match as Sized).length === 1, 8);
  return failed;
}
