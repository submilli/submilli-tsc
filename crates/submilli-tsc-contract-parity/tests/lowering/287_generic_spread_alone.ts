// result: 0
// A literal of only a spread of a value of a type parameter (INT-032): of
// TypeScript's type `T`, built as `{}` and viewed as `T`; the copy holds
// the value's fields.
function clone<T extends object>(t: T): T { return { ...t }; }
function main(): number {
  const o = clone({ a: 2 });
  if (o.a !== 2) return 1;
  return 0;
}
