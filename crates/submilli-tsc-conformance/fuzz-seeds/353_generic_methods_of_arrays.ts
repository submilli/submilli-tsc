// result: 0
// A call of a generic method of the global scope (INT-036): the method's
// own type argument is inferred from a closure's result or written, an
// argument the declaration types by it sits in the erased slot, and the
// result is cast back (`reduce`'s initial value).
function main(): number {
  const xs = [3, 1, 2];
  const doubled = xs.map((x) => x * 2);
  if (doubled.join(",") !== "6,2,4") { return 1; }
  const texts = xs.map((x, i) => String(x) + ":" + String(i));
  if (texts.join(" ") !== "3:0 1:1 2:2") { return 2; }
  const total = xs.reduce((a, x) => a + x, 0);
  if (total !== 6) { return 3; }
  const text = xs.reduce((a, x) => a + String(x), "");
  if (text !== "312") { return 4; }
  const back = xs.reduceRight((a, x) => a + String(x), "");
  if (back !== "213") { return 5; }
  const twice = xs.flatMap((x) => [x, x]);
  if (twice.join("") !== "331122") { return 6; }
  const of = Array.of(1, 2, 3);
  if (of.length !== 3 || of[2] !== 3) { return 7; }
  const from = Array.from(new Set([1, 1, 2]));
  if (from.length !== 2) { return 8; }
  const mapped = Array.from([1, 2], (x) => x + 1);
  if (mapped.join(",") !== "2,3") { return 9; }
  const widened = xs.map<number | string>((x) => (x > 1 ? x : "s"));
  if (widened.join("") !== "3s2") { return 10; }
  const bytes = new Uint8Array(3);
  bytes[0] = 5;
  bytes[1] = 6;
  if (bytes.reduce((a, x) => a + x, 0) !== 11) { return 11; }
  const nested = xs.map((x) => xs.map((y) => x * y).reduce((a, y) => a + y, 0));
  if (nested.join(",") !== "18,6,12") { return 12; }
  return 0;
}
