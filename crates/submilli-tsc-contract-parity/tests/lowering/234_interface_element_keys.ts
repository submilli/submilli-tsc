// result: 0
// A property of the script's interface by a key that is no literal
// (INT-030): the element by name, the key evaluated.
interface Box {
  a: number;
  b: number;
}
function key(): "a" | "b" {
  return "b";
}
function main(): number {
  const box: Box = { a: 1, b: 2 };
  const k = "a";
  if (box[k] !== 1) return 1;
  if (box[key()] !== 2) return 2;
  box[key()] = 5;
  if (box.b !== 5) return 3;
  return 0;
}
