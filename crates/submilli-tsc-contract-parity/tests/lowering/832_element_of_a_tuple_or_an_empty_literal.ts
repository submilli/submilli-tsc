// result: 0
// `(t || {})[0]`: TypeScript normalizes the literal, whose element is
// `undefined` (D-665 (2), I-557); the tuple's is read by index.
function first(t?: [number, string]): number | undefined { return (t || {})[0]; }
function second(t?: [number, string]): string | undefined { return (t || {})["1"]; }
function main(): number {
  if (first([3, "s"]) !== 3) { return 1; }
  if (first() !== undefined) { return 2; }
  if (second([3, "s"]) !== "s") { return 3; }
  if (second(undefined) !== undefined) { return 4; }
  return 0;
}
