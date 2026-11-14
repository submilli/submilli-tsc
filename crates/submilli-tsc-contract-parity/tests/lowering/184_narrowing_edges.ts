// result: 0
// Narrowed reads at the edges (INT-006): a number narrowed to the
// literal `0` is still the value it holds (`-0` gives `-Infinity`), a
// loop variable narrowed and assigned across `continue` and `break`,
// nested `? :`, and a read after a call that never returns.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function inverse(x: number): number {
  if (x === 0) {
    return 1 / x;
  }
  return 0;
}
function text(x: number): string {
  if (x === 0) {
    return String(1 / x);
  }
  return "";
}
function lit(x: 0 | 1): number {
  if (x === 0) {
    return 1 / x;
  }
  return x;
}
function loop(xs: string, limit: number | null): number {
  let n = 0;
  let i: number | null = 0;
  while (i !== null) {
    if (limit !== null && i >= limit) {
      i = null;
      continue;
    }
    if (xs.length === i) {
      break;
    }
    n = n + i;
    i = i + 1;
  }
  return n;
}
function chain(a: string | null, b: string | null, c: string): string {
  return a !== null ? a : b !== null ? b : c;
}
function never(): never {
  while (true) {}
}
function must(x: string | null): number {
  if (x === null) {
    never();
  }
  return x.length;
}
function main(): number {
  check(inverse(0) === Infinity, 1);
  check(inverse(-0) === -Infinity, 2);
  check(text(-0) === "-Infinity", 3);
  check(lit(0) === Infinity, 4);
  check(loop("abcd", null) === 6, 5);
  check(loop("abcd", 3) === 3, 6);
  check(chain(null, null, "c") === "c", 7);
  check(chain(null, "b", "c") === "b", 8);
  check(chain("a", "b", "c") === "a", 9);
  check(must("ab") === 2, 10);
  return failed;
}
