// result: 0
// The classes and the built-in interfaces of the global scope in a
// script's signatures, alone and in unions: errors, a byte array, sets.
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
function message(of: Error | undefined): string {
  return String(of);
}
function range(of: RangeError | null, fallback: TypeError | undefined): number {
  return 1;
}
function bytes(of: Uint8Array | undefined): string {
  return String(of);
}
function sets(of: Set<string> | undefined, also: ReadonlySet<number> | undefined): number {
  return 2;
}
function main(): number {
  check(message(undefined) === "undefined", 1);
  check(range(null, undefined) === 1, 2);
  check(bytes(undefined) === "undefined", 3);
  check(sets(undefined, undefined) === 2, 4);
  check(String(id<Error | undefined>(undefined)) === "undefined", 5);
  check(String(id<Set<string> | null>(null)) === "null", 6);
  return failed;
}
