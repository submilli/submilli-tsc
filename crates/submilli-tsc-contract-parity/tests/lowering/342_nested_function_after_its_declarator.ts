// result: 0
// A nested function is created right after the declarator it waits for
// (INT-021): the next declarator of the same statement calls it, as in
// JavaScript.
function main(): number {
  function read(): number {
    return first;
  }
  let first = 1,
    second = read() + 1;
  function scale(n: number): number {
    return n * factor + first;
  }
  const factor = 3,
    scaled = scale(second);
  first = 5;
  if (read() !== 5) return 1;
  return second === 2 && scaled === 7 ? 0 : 2;
}
