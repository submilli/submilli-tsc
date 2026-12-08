// result: 2 2 set5|3 2|4 2 set5set9
import { B, C, logged } from "@test/lib";

function main(): string {
  C.x = 5;
  const before = `${C.x} ${B.x} ${logged()}`;
  C.w();
  const after = `${C.x} ${B.x}`;
  B.x = 9;
  C.x = 4;
  return `${before}|${after}|${C.x} ${B.x} ${logged()}`;
}
