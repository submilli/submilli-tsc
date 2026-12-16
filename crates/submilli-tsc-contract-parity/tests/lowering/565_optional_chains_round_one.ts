// result: 0
// Optional chains of INT-062's first review round: a `?.` of a value
// TypeScript may find nullish through `undefined` (where the round had a
// union with `void`, row `void-position`'s error since PRF-002) or an
// unconstrained type parameter tests it; a tested chain that ends in a
// built-in method whose result is a primitive reads that result at the
// method's type; a `?.` after another, whose value only the chain's
// `undefined` could make nullish, is the plain call.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let args = 0;
function arg(): number {
  args = args + 1;
  return args;
}
function pick(b: boolean): ((n: number) => number) | undefined {
  if (b) {
    return (n: number): number => n * 3;
  }
  return undefined;
}
interface O {
  p?: number;
}
function remove(o: O | undefined): boolean {
  return delete o?.p;
}
function text<T>(x: T): string | undefined {
  return x?.toString();
}
function maybeText<T>(x: T | undefined): string | undefined {
  return x?.toString();
}
function size(s: string | undefined): number | undefined {
  return s?.length;
}
function has(xs: number[] | undefined): boolean | undefined {
  return xs?.includes(1);
}
function first(s: string | undefined): number | undefined {
  return s?.charCodeAt(0);
}
function member(m: Map<string, number> | undefined): boolean | undefined {
  return m?.has("a");
}
function fixed(n: number | undefined): string | undefined {
  return n?.toFixed?.(1);
}
function main(): number {
  check(pick(false)?.(arg()) === undefined && args === 0, 1);
  check(pick(true)?.(arg()) === 3 && args === 1, 2);
  check(remove(undefined) === true && remove({ p: 1 }) === true, 3);
  check(text(null) === undefined && text(undefined) === undefined && text(12) === "12", 4);
  check(maybeText(undefined) === undefined && maybeText("s") === "s", 5);
  check(size(undefined) === undefined && size("abc") === 3, 6);
  check(has([1]) === true && has([2]) === false && has(undefined) === undefined, 7);
  check(first("A") === 65 && first(undefined) === undefined, 8);
  check(member(new Map<string, number>([["a", 1]])) === true && member(undefined) === undefined, 9);
  check(fixed(2) === "2.0" && fixed(undefined) === undefined, 10);
  return failed;
}
