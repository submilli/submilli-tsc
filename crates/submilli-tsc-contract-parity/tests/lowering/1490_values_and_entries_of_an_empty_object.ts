// result: 0
// `Object.values` and `Object.entries` of a value typed `{}`, alone, in a union
// and as a type parameter's bound: the overload of a record takes none, as a
// `{}` may hold a primitive (row `routed-primitive-view`, O-597), and the next,
// of any object, does (INT-545, D-2030). What they give is `unknown`, also of a
// primitive that a `{}` holds.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Config {
  name: string;
  size: number;
}
interface Empty {}
function values(c: {}): unknown[] {
  return Object.values(c);
}
function entries(c: {}): [string, unknown][] {
  return Object.entries(c);
}
function summary(c: {}): string {
  const names = Object.keys(c);
  return names.length + ":" + Object.entries(c).map(([k, v]) => k + "=" + String(v)).join(",");
}
function bounded<T extends {}>(c: T): string {
  return JSON.stringify(Object.values(c));
}
function either(c: string[] | {}): string {
  return JSON.stringify(Object.values(c));
}
function ofEmpty(c: Empty): number {
  return Object.values(c).length + Object.entries(c).length;
}
function main(): number {
  const config: Config = { name: "a", size: 2 };
  check(JSON.stringify(values(config)) === '["a",2]', 1);
  check(JSON.stringify(entries(config)) === '[["name","a"],["size",2]]', 2);
  check(summary(config) === "2:name=a,size=2", 3);
  check(bounded(config) === '["a",2]', 4);
  check(either(["x", "y"]) === '["x","y"]', 5);
  check(either(config) === '["a",2]', 6);
  check(ofEmpty({}) === 0, 7);
  check(values(5).length === 0, 8);
  check(entries(true).length === 0, 9);
  check(JSON.stringify(values("ab")) === '["a","b"]', 10);
  const none = {};
  check(Object.values(none).length + Object.entries(none).length === 0, 11);
  const shape: { inner: {} } = { inner: { k: 1 } };
  check(JSON.stringify(Object.entries(shape.inner)) === '[["k",1]]', 12);
  return failed;
}
