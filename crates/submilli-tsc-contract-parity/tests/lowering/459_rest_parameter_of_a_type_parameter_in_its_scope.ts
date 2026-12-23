// result: 2|2|3|3|2
// A rest parameter of a type parameter's type, called in the type
// parameter's scope with a spread of a value of it (INT-050): the callee
// gets a copy, as JavaScript packs it, so its writes are its own.
// Since `e319ffe7` the back end tests a value viewed through its type
// parameter's bound against the type argument (I-868, row
// `erased-view-check`): in the ledger.
function run<T extends number[]>(...xs: T): number {
  const f = (...ys: T): number => ys.length;
  return f(...xs);
}
// (PRF-020, D-933) a readonly bound: `T` escapes into `f`, and the tuple
// inferred for it fails a mutable `number[]` bound (`array-invariance`).
function call<T extends readonly number[]>(f: (...args: T) => number, ...args: T): string {
  const n = f(...args);
  return n + "|" + args.length;
}
function outer<T extends number[]>(...xs: T): string {
  const inner = (...ys: T): number => {
    ys.push(1);
    return ys.length;
  };
  return inner(...xs) + "|" + xs.length;
}
function main(): string {
  const pushes = (...xs: number[]): number => {
    xs.push(9);
    return xs.length - 2;
  };
  return run(4, 5) + "|" + call(pushes, 1, 2, 3) + "|" + outer(4, 5);
}
