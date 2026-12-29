// result: 1 undefined / 2 7 / 3 / 4 undefined / 5 7 / undefined 6
// Members read off a union with an object literal of the read's own that
// spreads a value, where the literal or the value's type lists the member
// (row `spread-normalized-member`, O-584).
interface Options {
  a: number;
  b?: number;
}
function listed(o: Options | undefined, x: Options): unknown {
  return (o ?? { ...x }).b;
}
function defaulted(o: Options | undefined, x: Options): number {
  const { b = 7 } = o ?? { ...x };
  return b;
}
function written(o: Options | undefined, x: { a: number }): unknown {
  return (o ?? { ...x, b: 3 }).b;
}
function literals(o: Options | undefined, c: boolean): unknown {
  return (o ?? { a: 1, ...(c ? { b: 4 } : {}) }).b;
}
function assigned(o: Options | undefined, x: Options): number {
  let b: number;
  ({ b = 7 } = o || { ...x });
  return b;
}
function looped(os: (Options | undefined)[], x: Options): string {
  const seen: unknown[] = [];
  for (const { b } of os.map((o) => o ?? { ...x })) {
    seen.push(String(b));
  }
  return seen.join(" ");
}
function main(): string {
  return [
    `${listed(undefined, { a: 0, b: 1 })} ${listed({ a: 1 }, { a: 0, b: 1 })}`,
    `${defaulted(undefined, { a: 0, b: 2 })} ${defaulted(undefined, { a: 0 })}`,
    written(undefined, { a: 1 }),
    `${literals(undefined, true)} ${literals(undefined, false)}`,
    `${assigned(undefined, { a: 0, b: 5 })} ${assigned({ a: 1 }, { a: 0, b: 5 })}`,
    looped([{ a: 1 }, undefined], { a: 0, b: 6 }),
  ].join(" / ");
}
