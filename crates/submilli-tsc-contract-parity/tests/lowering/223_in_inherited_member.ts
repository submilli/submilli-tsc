// result: 0
// `in` sees a member the value inherits (INT-030): JavaScript's `in` reads
// the prototype chain, so every object has `toString`.
function main(): number {
  const o: { a: number } = { a: 1 };
  if (!("toString" in o)) return 1;
  return 0;
}
