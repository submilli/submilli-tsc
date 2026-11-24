// result: 0
// `delete` in an optional chain (INT-062, CD-009's `DeleteField`):
// `delete o?.p` is `true` where `o` is nullish, and removes the optional
// property otherwise.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Item {
  p?: number;
  inner?: { q?: string };
}
function remove(o: Item | undefined): boolean {
  return delete o?.p;
}
function noItem(): Item | undefined {
  return undefined;
}
function main(): number {
  const item: Item = { p: 1, inner: { q: "a" } };
  check(remove(item) === true && !("p" in item), 1);
  check(remove(undefined) === true, 2);
  const some: Item | undefined = item;
  check((delete some?.inner?.q) === true && item.inner !== undefined && !("q" in item.inner), 3);
  const none = noItem();
  check((delete none?.inner?.q) === true, 4);
  return failed;
}
