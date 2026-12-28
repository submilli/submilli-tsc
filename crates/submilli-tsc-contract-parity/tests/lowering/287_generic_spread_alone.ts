// result: 0
// A literal of only a spread of a value of a type parameter (INT-032): of
// TypeScript's type `T`, built as `{}` and viewed as `T`; the copy holds
// the value's fields. Until `00c48549` (SUB-2362, INT-041's re-pin) the
// back end gave a module that did not load, row `generic-spread-alone`.
function clone<T extends { a: number }>(t: T): T { return { ...t }; }
function main(): number {
  const o = clone({ a: 2 });
  if (o.a !== 2) return 1;
  return 0;
}
