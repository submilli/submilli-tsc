// result: 0
// A spread of a value of a type parameter, or of a generic mapped type
// (`Partial<T>`, `Pick<T, K>`), beside other members (INT-032): the
// literal, of TypeScript's generic type (`T & { x: number }`), is built by
// name at run time and viewed as that type; the members run and copy in
// order. (Of a bound of named fields: any other is row `generic-spread`'s
// error, O-133, PRF-061.)
interface Named { name: string }
function withX<T extends { a: number }>(t: T) { return { ...t, x: 1 }; }
function under<T extends { x: number } | { y: number }>(t: T) { return { x: 1, ...t }; }
function tagged<T extends Named>(t: T) { return { ...t, tag: t.name.length }; }
function partial<T>(p: Partial<T>) { const o = { ...p, x: 1 }; return o.x; }
function picked<T, K extends keyof T>(p: Pick<T, K>) { const o = { x: 2, ...p }; return Object.keys(o).length; }
function main(): number {
  const o = withX({ a: 2, x: 9 });
  if (o.a !== 2 || o.x !== 1) return 1;
  const u = under({ x: 3 });
  if (u.x !== 3) return 2;
  const n = tagged({ name: "abc", extra: true });
  if (n.tag !== 3 || n.name !== "abc" || !n.extra) return 3;
  if (partial<{ a: number }>({ a: 1 }) !== 1) return 4;
  if (picked<{ a: number; b: number }, "a">({ a: 1 }) !== 2) return 5;
  return 0;
}
