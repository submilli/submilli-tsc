// result: {"x":1} f,x 1 {"h":"a","n":2} 1{"k":1,"x":1} {} {"0":1,"1":2} 1 true
// `Object.assign` of a class's instance or an array, whose value is the
// target with the source's own properties and no instance (INT-160, row
// `object-assign-instance-source`): lowered where it is used at `unknown`,
// `object` or a type of own fields; a read of a member the instance's class
// has is an error (O-217, `1186_values_of_object_assign.ts`).
class P {
  x = 1;
  f = (): number => 3;
  m(): number {
    return 2;
  }
}
interface X {
  x: number;
}
class Cfg {
  h = "a";
  n = 1;
}
class Store {
  constructor(readonly cfg: Cfg) {}
  with(o: Partial<Cfg>): Partial<Cfg> {
    return Object.assign({}, this.cfg, o);
  }
}
function text(v: unknown): string {
  return JSON.stringify(v);
}
function read(v: X): string {
  return String(v.x);
}
function main(): string {
  const p = new P();
  const held = Object.assign({}, p);
  const wide: X | null = Object.assign({ k: 1 }, p);
  return [
    text(Object.assign({}, p)),
    Object.keys(held).sort().join(),
    read(held),
    text(new Store(new Cfg()).with({ n: 2 })),
    String(wide.x) + text(wide),
    text(Object.assign({}, new Map<string, number>())),
    text(Object.assign({}, [1, 2])),
    String(Object.assign(new P(), { x: 1 }).x),
    String(Object.assign(p, { x: 1 }) === p),
  ].join(" ");
}
