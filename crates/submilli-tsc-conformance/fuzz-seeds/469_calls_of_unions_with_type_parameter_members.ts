// result: ab|Y|ab|X|Z|3|q|a|b|3|4|5
// Calls of values whose type is built from type parameters (INT-050):
// a dispatch group's field of a generic intersection's type (`F & { tag?:
// 1 }`), of a union of type parameters (`F | G`) and of a type parameter
// beside a plain function type (`F | (() => R)`); a callee of such a
// union called through the call's union signature.
function trimTagged<F extends () => string>(x: string | { trim: F & { tag?: 1 } }): string {
  return x.trim();
}
function trimEither<F extends () => string, G extends () => string>(
  x: string | { trim: F } | { trim: G; k: 1 },
): string {
  return x.trim();
}
function getEither<R, F extends () => R>(x: { get: F } | { get: () => R }): R {
  return x.get();
}
function callEither<F extends () => string>(x: F | (() => string)): string {
  return x();
}
function callBoth<F extends (n: number) => number, G extends (n: number) => number>(x: F | G, n: number): number {
  return x(n);
}
function getField<R, F extends () => R>(o: { get: F } | { get: () => R; k: 1 }): R {
  return o.get();
}
function main(): string {
  // (PRF-020, D-933) the field's arrow is declared at the tagged type: an
  // arrow nested in an object literal lacks the optional member `tag`.
  const trimY: (() => string) & { tag?: 1 } = (): string => "Y";
  return [
    trimTagged("  ab  "),
    trimTagged({ trim: trimY }),
    trimEither(" ab "),
    trimEither({ trim: (): string => "X" }),
    trimEither({ trim: (): string => "Z", k: 1 }),
    String(getEither({ get: (): number => 3 })),
    getEither({ get: (): string => "q" }),
    callEither((): string => "a"),
    callEither<() => string>((): string => "b"),
    String(callBoth((n: number): number => n + 2, 1)),
    String(callBoth((n: number): number => n * 2, 2)),
    String(getField({ get: (): number => 5 })),
  ].join("|");
}
