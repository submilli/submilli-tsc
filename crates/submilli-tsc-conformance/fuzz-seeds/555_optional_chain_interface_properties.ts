// result: 0
// Optional chains of the properties of the global scope's interfaces
// (INT-062): a string's, an array's and a map's getters behind `?.`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function size(s: string | undefined): number | undefined {
  return s?.length;
}
function count(xs: number[] | null): number {
  return xs?.length ?? -1;
}
function noMap(): Map<string, number> | undefined {
  return undefined;
}
function main(): number {
  check(size("abc") === 3, 1);
  check(size(undefined) === undefined, 2);
  check(count([1, 2]) === 2, 3);
  check(count(null) === -1, 4);
  const m: Map<string, number> | undefined = new Map<string, number>();
  m?.set("a", 1);
  check(m?.size === 1, 5);
  const none = noMap();
  check(none?.size === undefined, 6);
  const words: { name: string }[] | undefined = [{ name: "ab" }];
  check(words?.[0]?.name.length === 2, 7);
  return failed;
}
