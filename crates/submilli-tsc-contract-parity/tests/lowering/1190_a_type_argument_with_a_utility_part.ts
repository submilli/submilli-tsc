// result: 4
// A type argument that is an intersection with a utility type over a type
// parameter, tested where the callee casts to its own (INT-127, D-1181; row
// `utility-type-argument`, SUB-2856, I-1376: the back end's descriptor of it
// throws, where its test of a cast written to it runs).

type Id<T> = Readonly<T> & { id: number };
function present<U>(u: U | undefined): U {
  if (u === undefined) {
    throw new Error("absent");
  }
  return u as U;
}
function first<T extends object>(xs: Id<T>[]): Id<T> {
  return present(xs[0]);
}

function main(): number {
  return first<{ a: number }>([{ a: 1, id: 4 }]).id;
}
