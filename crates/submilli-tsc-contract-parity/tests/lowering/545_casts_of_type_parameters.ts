// result: 0
// Casts built from type parameters alone (INT-023, D-127): the back end
// tests a type parameter's leaf with the caller's descriptor (SUB-2151),
// so `as T`, `as T[]`, `as { v: T }` and `as T | null` check the value
// against the type the call passes, and throw where it is not one (the
// operator's O-40; JavaScript runs each cast as nothing, so checks 6 to 9
// see no throw there). A proven cast to a type computed from type
// parameters (`k as keyof T` of a `keyof T & string`) tests nothing.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function asT<T>(u: unknown): T {
  return u as T;
}
function asList<T>(u: unknown): T[] {
  return u as T[];
}
function asBox<T>(u: unknown): { v: T } {
  return u as { v: T };
}
function asOptional<T>(u: unknown): T | null {
  return u as T | null;
}
function keyed<T extends { a: number }>(k: keyof T & string): boolean {
  const key = k as keyof T;
  return key === "a";
}
function throws(run: () => unknown): boolean {
  try {
    run();
    return false;
  } catch {
    return true;
  }
}
function main(): number {
  check(asT<number>(3) === 3, 1);
  check(asList<string>(["a", "b"]).join("") === "ab", 2);
  check(asBox<boolean>({ v: true }).v, 3);
  check(asOptional<number>(null) === null, 4);
  check(asOptional<number>(2) === 2, 5);
  check(throws(() => asT<number>("x")), 6);
  check(throws(() => asList<number>(["x"])), 7);
  check(throws(() => asBox<string>({ v: 1 })), 8);
  check(throws(() => asOptional<string>(3)), 9);
  check(keyed<{ a: number }>("a"), 10);
  return failed;
}
