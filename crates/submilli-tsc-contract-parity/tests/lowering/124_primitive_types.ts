// result: 0
// `bigint`, `null`, `never`, `object`, `{}` and `unknown` in a script's
// signatures, with values of them.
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
function big(of: bigint): string {
  return String(of);
}
function nullable(x: number | null): string {
  return String(x);
}
function never(): never {
  // (Nothing runs past `assert(false)`: PRF-134.)
  assert(false, "never returns");
}
function anything(x: object | undefined, y: {} | undefined, z: unknown): string {
  return String(z);
}
function main(): number {
  check(big(BigInt("5")) === "5", 1);
  check(nullable(null) === "null", 2);
  check(nullable(1) === "1", 3);
  check(anything(undefined, undefined, 2) === "2", 4);
  check(anything(undefined, "y", null) === "null", 5);
  check(String(id<bigint>(BigInt("12"))) === "12", 6);
  return failed;
}
