// result: 0
// Mapped and utility types over the built-in interfaces and classes
// (`Map` a class since SUB-489, INT-123): each is the object type of the
// members, in a script's signatures, and `Readonly<Partial<Console>>`
// holds `console`.
import { decodeQuery } from "submilli:url";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id<T>(x: T): T {
  return x;
}
function size(of: Pick<String, "length"> | undefined): number {
  return 1;
}
function view(of: Readonly<Map<string, string>> | undefined, query: Map<string, string>): number {
  return query.size;
}
// (PRF-020, D-933) restated at `Readonly<Partial<Console>>`: `console`'s
// required writable members do not hold at writable optional ones.
function keep(of: Readonly<Partial<Console>>): Readonly<Partial<Console>> {
  return of;
}
function mapped(of: { [K in "length" | "at"]: string[][K] } | undefined): number {
  return 4;
}
function main(): number {
  check(size(undefined) === 1, 1);
  check(view(undefined, decodeQuery("a=1&b=2")) === 2, 2);
  const held = keep(console);
  check(mapped(undefined) === 4, 3);
  check(String(id<Pick<String, "length"> | undefined>(undefined)) === "undefined", 4);
  return failed;
}
