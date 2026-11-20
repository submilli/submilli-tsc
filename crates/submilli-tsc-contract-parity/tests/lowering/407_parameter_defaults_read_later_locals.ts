// result: 0
// A parameter's default reads a local declared after the closure or the
// nested function is created (CD-014, INT-040): the local of the block
// around, never one the body declares of the same name, whose scope is
// the body's (the parameters' defaults run before the body, in a scope of
// their own).
function main(): number {
  const plain = (n: number = later): number => n;
  const later = 3;
  if (plain() !== 3 || plain(5) !== 5) return 1;
  const shadowed = (n: number = y): number => {
    const y = 10;
    return n + y;
  };
  const y = 1;
  if (shadowed() !== 11) return 2;
  function nested(n: number = z): number {
    const z = 20;
    return n + z;
  }
  const z = 2;
  if (nested() !== 22) return 3;
  return 0;
}
