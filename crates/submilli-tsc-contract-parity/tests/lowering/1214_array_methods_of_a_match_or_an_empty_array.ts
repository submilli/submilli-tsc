// result: 0
// The array methods of `match(...) ?? []` and a regex match at a readonly array of a
// wider type (row `array-invariance`; D-1232, I-924 and I-926). An interface that
// extends an array is upstream's row `array-base`, and is not run.
let failed = 0;
function check(value: string, expected: string, name: string): void {
  if (value !== expected) {
    failed += 1;
    console.log(`${name}: ${value}`);
  }
}
// An array method of a union makes an array of its own.
function filter(): string {
  function main(): string { const words = ("ab cd".match(/\w+/g) ?? []).filter((word) => word !== undefined); return JSON.stringify(words); }
  return main();
}
function filterWider(): string {
  function main(): string { const words: (string | undefined | null)[] = ("ab cd".match(/\w+/g) ?? []).filter((word) => word !== undefined); words.push(null); return JSON.stringify(words); }
  return main();
}
function map(): string {
  function main(): string { const words = ("ab cd".match(/\w+/g) ?? []).map((word) => word); return JSON.stringify(words); }
  return main();
}
function slice(): string {
  function main(): string { const words = ("ab cd".match(/\w+/g) ?? []).slice(1); return JSON.stringify(words); }
  return main();
}
function sort(): string {
  function main(): string { const words = ("cd ab".match(/\w+/g) ?? []).sort(); return JSON.stringify(words); }
  return main();
}
function reverse(): string {
  function main(): string { const words = ("cd ab".match(/\w+/g) ?? []).reverse(); return JSON.stringify(words); }
  return main();
}
function flatmap(): string {
  function main(): string { const words = ("cd ab".match(/\w+/g) ?? []).flatMap((w) => [w]); return JSON.stringify(words); }
  return main();
}
function arrOr(): string {
  function main(): string { const words = ("ab cd".match(/\w+/g) || []).filter((word) => word !== undefined); return JSON.stringify(words); }
  return main();
}
function cond(): string {
  function f(m: string[] | null): (string | null)[] { return (m ? m : []).filter((word) => word !== ""); }
  function main(): string { return JSON.stringify(f(["a"])); }
  return main();
}
function madeSortUnion(): string {
  const flag = [1].length > 0;
  const x = (flag ? ["b", "a"] : [null as string | null]).sort();
  function main(): string { x.push(null); return JSON.stringify(x); }
  return main();
}
// An interface over an array relates to a readonly one by its elements.
function rxRo(): string {
  function n(xs: readonly unknown[]): number { return xs.length; }
  function main(): string { return String(n("a".match(/a/)!)); }
  return main();
}
function rxRoConst(): string {
  const m: readonly (string | undefined | null)[] = "a".match(/a/)!;
  function main(): string { return JSON.stringify([...m]); }
  return main();
}
function rxExec(): string {
  function n(xs: readonly unknown[]): number { return xs.length; }
  function main(): string { return String(n(/a/.exec("a")!)); }
  return main();
}
function main(): number {
  check(filter(), "[\"ab\",\"cd\"]", "filter");
  check(filterWider(), "[\"ab\",\"cd\",null]", "filterWider");
  check(map(), "[\"ab\",\"cd\"]", "map");
  check(slice(), "[\"cd\"]", "slice");
  check(sort(), "[\"ab\",\"cd\"]", "sort");
  check(reverse(), "[\"ab\",\"cd\"]", "reverse");
  check(flatmap(), "[\"cd\",\"ab\"]", "flatmap");
  check(arrOr(), "[\"ab\",\"cd\"]", "arrOr");
  check(cond(), "[\"a\"]", "cond");
  check(madeSortUnion(), "[\"a\",\"b\",null]", "madeSortUnion");
  check(rxRo(), "1", "rxRo");
  check(rxRoConst(), "[\"a\"]", "rxRoConst");
  check(rxExec(), "1", "rxExec");
  return failed;
}
