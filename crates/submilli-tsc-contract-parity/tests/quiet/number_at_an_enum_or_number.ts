// A `number` held at `E | number`: the `number` member takes it
// (`nominal-enums` is about a place of enum members alone).
enum E {
  A = 1,
  B,
}
function main(): string {
  const n: number = 0;
  const z: E | number = n;
  return String(z || "d");
}
