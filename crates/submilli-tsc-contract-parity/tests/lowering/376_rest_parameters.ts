// result: 0
// Rest parameters (INT-037): a call packs the arguments past the fixed
// parameters into the rest parameter's array, an empty one where there
// are none; of the script's functions, closures, nested and generic
// functions.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function sum(first: number, ...rest: number[]): number {
  let total = first;
  let i = 0;
  while (i < rest.length) {
    total = total + rest[i];
    i = i + 1;
  }
  return total;
}
function joined(...parts: string[]): string {
  return parts.join("-");
}
function lengths(...items: { name: string }[]): number {
  return items.length === 0 ? -1 : items[items.length - 1].name.length;
}
function count<T>(...items: T[]): number {
  return items.length;
}
function last<T>(fallback: T, ...items: T[]): T {
  return items.length === 0 ? fallback : items[items.length - 1];
}
function both(a?: number, ...more: number[]): string {
  return String(a) + ":" + String(more.length);
}
function main(): number {
  check(sum(1) === 1, 1);
  check(sum(1, 2, 3) === 6, 2);
  check(joined() === "", 3);
  check(joined("a", "b", "c") === "a-b-c", 4);
  check(lengths() === -1 && lengths({ name: "ab" }, { name: "xyz" }) === 3, 5);
  check(count() === 0 && count(1, 2, 3) === 3 && count<string>("a") === 1, 6);
  check(last(0, 4, 5) === 5 && last("z") === "z", 7);
  check(both() === "undefined:0" && both(1, 2, 3) === "1:2", 8);
  const all = (...xs: number[]): number => xs.length;
  check(all() === 0 && all(1, 2) === 2, 9);
  function nested(head: string, ...tail: string[]): string {
    return head + tail.length;
  }
  check(nested("a") === "a0" && nested("b", "c", "d") === "b2", 10);
  return failed;
}
