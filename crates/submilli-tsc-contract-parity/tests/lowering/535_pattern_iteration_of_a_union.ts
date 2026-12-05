// result: 0
// An array pattern of a value whose members share no one iterator
// interface, with a default between the iterator's steps (INT-061,
// D-387): the iterator is the prelude's `Iterable#iterator` of the value,
// as upstream's `for…of` takes it, which the back end dispatched for no
// receiver of a union until `465e9495` (SUB-2456, I-279, row
// `union-iterable-dispatch`); a union of sets and a union of a `Set` and a
// `Map` run.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function strings(u: string | Set<string>): string {
  const [a = "z", b = "y"] = u;
  return a + b;
}
function arrays(u: number[] | Set<number>): string {
  const [a = 1, b = 2] = u;
  return `${a}${b}`;
}
function pairs(u: Set<number> | Map<number, number>): string {
  const [a = 1] = u;
  return JSON.stringify(a);
}
function main(): number {
  check(strings("q") + strings(new Set(["w"])) === "qywy", 1);
  check(arrays([5]) + arrays(new Set([6])) === "5262", 2);
  check(pairs(new Set([3])) + pairs(new Map([[1, 2]])) + pairs(new Set()) === "3[1,2]1", 3);
  return failed;
}
