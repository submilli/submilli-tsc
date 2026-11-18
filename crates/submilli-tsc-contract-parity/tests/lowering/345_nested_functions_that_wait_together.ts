// result: 0
// Nested functions that name each other (INT-021): each is created once
// the locals it reads, and those the functions it names read, are
// declared, so every one of them holds the others when it runs.
function main(): number {
  function even(n: number): boolean {
    return n === 0 ? true : odd(n - 1);
  }
  function odd(n: number): boolean {
    return n === 0 ? false : even(n - 1) && limit > 0;
  }
  function start(): boolean {
    return run(4);
  }
  function run(n: number): boolean {
    return even(n);
  }
  const limit = 1;
  let count = 0;
  function bump(): void {
    count = count + limit;
  }
  bump();
  bump();
  if (!start()) return 1;
  if (odd(4)) return 2;
  const held = even;
  if (held !== even) return 3;
  return count === 2 ? 0 : 4;
}
