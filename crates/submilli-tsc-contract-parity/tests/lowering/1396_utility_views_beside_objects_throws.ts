// throws: Error: empty
// console: 3
// console: 5
// A failing run through INT-101's views: a member of a `Partial` over a
// string's bound read off a string, one of a `Record` of a key of a type
// parameter, then one of an empty object, which has none.
function lengthOf<T extends string>(o: Partial<T>): number {
  const n = o.length;
  if (n === undefined) {
    throw new Error("empty");
  }
  return n;
}
function known<K extends string>(o: Record<K | "c", number>): number {
  return o.c;
}
function ofNothing<T extends string>(): number {
  const o: Partial<T> = {};
  return lengthOf<T>(o);
}
function main(): number {
  console.log(String(lengthOf<string>("abc")));
  console.log(String(known<"q">({ q: 8, c: 5 })));
  return ofNothing<string>();
}
