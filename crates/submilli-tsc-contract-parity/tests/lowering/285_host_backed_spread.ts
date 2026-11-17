// result: 0
// The spread of a value of a host-backed interface of the standard library
// (row `spread-host-backed`, INT-032): its properties are copied as
// TypeScript types them, a later member overwrites one, and an earlier one
// is overwritten.
import { stat, writeText } from "submilli:fs";
function main(): number {
  writeText("d.txt", "abc");
  const s = stat("d.txt");
  const c = { ...s };
  if (c.size !== 3 || c.kind !== "file" || !(c.modifiedAt > 0)) return 1;
  const over = { ...s, size: 10 };
  if (over.size !== 10 || s.size !== 3) return 2;
  const under = { extra: 1, ...s };
  if (under.extra !== 1 || Object.keys(under).length !== 4) return 3;
  return 0;
}
