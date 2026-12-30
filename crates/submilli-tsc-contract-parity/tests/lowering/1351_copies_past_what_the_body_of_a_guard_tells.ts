// result: 1 9|2 7|2 2|2 2 5|2:2:7 3 4|1:4 m 3
// What an `Object.assign` of a type parameter's value gives where a test that
// only its own reading tells keeps from the copy what it would lack (I-2547):
// by the body of a guard, past a predicate that takes the value for another
// class's, of a path, and of what a constructor alone gives a field. Also what
// a literal gives beside an instance that is not copied (I-2549).
class P {
  x = 1;
  m(): number {
    return this.x + 1;
  }
}
class Twin {
  x = 6;
  m(): number {
    return this.x + 1;
  }
}
interface Row {
  a: number;
}
function isP(v: unknown): v is P {
  return v instanceof P;
}
function isObject(v: unknown): v is object {
  return typeof v === "object" && v !== null;
}
function isRow(v: unknown): v is Row {
  return typeof v === "object" && v !== null && "a" in v && typeof v.a === "number";
}
function isRows(v: unknown): v is Row[] {
  return Array.isArray(v) && v.every(isRow);
}
function clone<T>(t: T): T {
  if (!isObject(t)) return t;
  return Object.assign({}, t);
}
function classes<T extends object>(t: T): T {
  if (isP(t)) return t;
  if (t instanceof Twin) return t;
  return Object.assign({}, t);
}
function member<T extends object>(o: { v: T }): T {
  if (o.v instanceof P) return o.v;
  return Object.assign({}, o.v);
}
function first<T extends object>(ts: T[]): T {
  return ts[0] instanceof P ? ts[0] : Object.assign({}, ts[0]!);
}
class Box<T extends object> {
  constructor(readonly v: T) {}
  copy(): T {
    return Object.assign({}, this.v);
  }
}
class Field<T extends object> {
  v: T;
  constructor(v: T) {
    this.v = v;
  }
  copy(): T {
    if (this.v instanceof P) return this.v;
    return Object.assign({}, this.v);
  }
}
function boxed<U extends object>(u: U): U {
  if (u instanceof P) return u;
  return new Box(u).copy();
}
function rows<T extends object>(t: T): T {
  if (isRows(t)) return t;
  return Object.assign({}, t);
}
function beside<T extends object>(p: { v: T }, w: T): T {
  return Object.assign({}, w);
}
function main(): string {
  const list: Row[] = [{ a: 1 }];
  const from = { k: 5 };
  const to = boxed(from);
  from.k = 6;
  return [
    `${clone(() => 1)()} ${clone({ n: 9 }).n}`,
    `${classes(new P()).m()} ${classes(new Twin()).m()}`,
    `${member({ v: new P() }).m()} ${first([new P()]).m()}`,
    `${boxed(new P()).m()} ${new Field(new P()).copy().m()} ${to.k}`,
    `${member({ v: { q: 2 } }).q}:${first([{ q: 2 }]).q}:${new Field({ q: 7 }).copy().q} ${beside({ v: new P() }, { x: 1, m: () => 3 }).m()} ${new Box({ b: 4 }).copy().b}`,
    `${rows(list).length}:${rows({ a: 4 }).a} ${clone("m")} ${clone(3)}`,
  ].join("|");
}
