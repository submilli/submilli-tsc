// result: 1,x|a:1,b:2|k,q|3:9|x|x:4|5:x|2|m|1,2,3|a,b
// The copies PRF-061's rules leave and the repairs they name: a generic
// value of named fields, spread and as a rest (rows `generic-spread`,
// O-133, `generic-rest`, O-146); a class's instance at its own type, and its
// fields by name (`generic-instance-spread`, O-168); an interface of fields
// (`interface-instance-spread`, O-169); an object type of a method that a
// literal made (`object-instance-spread`, O-182); an optional mapped type
// over a class; the needed properties of a built-in's value
// (`spread-built-in-instance`, O-134) and an array copied as one
// (`spread-built-in`, O-118); a rest of `this` by its fields
// (`this-mapped-rest`, O-181).
class Q {
  x = 1;
  m(): number {
    return this.x + 1;
  }
  fields(v: Pick<this, "x">): string {
    const { ...rest } = v;
    return Object.keys(rest).join();
  }
}
interface Fields {
  k: number;
}
interface Task {
  k: number;
  run: () => number;
}
function named<T extends { a: number }>(t: T): T & { b: number } {
  return { ...t, b: 2 };
}
function without<T extends { a: number }>(t: T): string {
  const { a, ...rest } = t;
  return Object.keys(rest).join();
}
function some<T extends Q>(v: Partial<T>): Partial<T> {
  return { ...v };
}
function show(o: object): string {
  return Object.entries(o)
    .map(([key, value]) => key + ":" + String(value))
    .join();
}
function main(): string {
  const q = new Q();
  const copy = { ...q };
  const fields: Fields = { k: 1 };
  const literal: { n: number; m(): number } = { n: 9, m: () => 3 };
  const again = { ...literal };
  const task: Task = { k: 1, run: () => 2 };
  const e = new Error("m");
  const { message } = e;
  return [
    String(copy.x) + "," + Object.keys(copy).join(),
    show(named({ a: 1 })),
    Object.keys({ ...fields, q: 1 }).join(),
    String(again.m()) + ":" + String(again.n),
    q.fields(q),
    show(some<Q>({ x: 4 })),
    String([..."hello"].length) + ":" + Object.keys({ x: q.x }).join(),
    String({ ...task }.run()),
    { message, name: e.name }.message,
    [...[1, 2], 3].join(),
    "a," + without({ a: 1, b: 2 }),
  ].join("|");
}
