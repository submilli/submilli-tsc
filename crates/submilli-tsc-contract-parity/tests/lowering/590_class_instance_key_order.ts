// result: 0
// console: c,a
// console: {"c":3,"a":1}
// `Object.keys` and JSON.stringify of a class's instance give its keys in
// the order the constructor defined them: a parameter property before
// the fields (INT-024). Upstream defect, row `sorted-keys` (SUB-2168):
// the back end gives them sorted by name.
class C {
  a: number = 1;
  constructor(public c: number) {}
}
function main(): number {
  const o = new C(3);
  console.log(Object.keys(o).join(","));
  console.log(JSON.stringify(o));
  return 0;
}
