// A closure that reads a captured `const` the test around it narrowed,
// and a captured `let` no function assigns after the closure is made: the
// narrowing holds whenever the closure runs.
function main(): string {
  const c: string | number = Math.random() < 2 ? "abc" : 1;
  let l: string | number = "de";
  if (typeof c === "string" && typeof l === "string") {
    const read = (): number => c.length + l.length;
    return String(read());
  }
  return "x";
}
