// result: 0
// A class's fields of another class declared after it, an array of
// instances, and a field of a union narrowed by `typeof` through `this`
// (INT-024, D-414).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Holder {
  v: string | number = 1;
  items: Item[] = [];
  child: Item = new Item("c");
  len(): number {
    if (typeof this.v === "string") { return this.v.length; }
    return this.v;
  }
  add(name: string): number { this.items.push(new Item(name)); return this.items.length; }
}
class Item {
  constructor(readonly name: string) {}
  shout(): string { return this.name.toUpperCase(); }
}
function main(): number {
  const h = new Holder();
  check(h.len() === 1, 1);
  h.v = "abcd";
  check(h.len() === 4, 2);
  check(h.add("a") === 1 && h.add("b") === 2, 3);
  check(h.items.map((i) => i.shout()).join("") === "AB", 4);
  check(h.child.shout() === "C", 5);
  const first = h.items[0];
  check(first !== undefined && first.name === "a", 6);
  return failed;
}
