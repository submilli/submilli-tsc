// result: 0
// Row `missing-value` (INT-010, D-769): a literal's member takes a missing
// read as `undefined` only where the literal's value is held at the type
// the member's contextual type comes from (a written local, result,
// parameter, cast) and that type is no union but for `undefined`. Under
// `satisfies`, a spread or a conditional, as a destructuring's value, and
// held at a union (whose member TypeScript picks by the literal's own type:
// by `in`, a discriminant, a store), the literal is held at TypeScript's
// own type of it, which has no room for `undefined`: the read throws.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function throwsMissing(f: () => void): boolean {
  try {
    f();
  } catch (e) {
    return e instanceof Error && e.name === "MissingValueError";
  }
  return false;
}
function takes(o: { a?: number }): number {
  return o.a ?? 1;
}
function written(xs: number[]): { a?: number } {
  return { a: xs[5] };
}
type U = { a: number } | { a?: number; b: 1 };
function picked(o: U): number {
  return !("b" in o) ? o.a : 0;
}
function writtenUnion(xs: number[]): U {
  return { a: xs[5] };
}
class Field {
  static xs: number[] = [];
  p: U = { a: Field.xs[5] };
}
function main(): number {
  const xs: number[] = [];
  // Held at the written type: the member takes `undefined`.
  const o: { a?: number } = { a: xs[5] };
  check((o.a ?? 1) === 1 && "a" in o, "a written local");
  const nested: { p: { a?: number } } = { p: { a: xs[5] } };
  check((nested.p.a ?? 1) === 1, "a nested member of a written local");
  check((written(xs).a ?? 1) === 1, "a written result");
  check(takes({ a: xs[5] }) === 1, "a parameter");
  const cast = { a: xs[5] } as { a?: number };
  check((cast.a ?? 1) === 1, "a cast");
  const list: (number | undefined)[] = [xs[5]];
  check(list[0] === undefined && list.length === 1, "an element of a written local");
  const maybe: { a?: number } | undefined = { a: xs[5] };
  check((maybe.a ?? 1) === 1, "a written local whose type adds `undefined`");
  // Held at TypeScript's own type of the literal: the read throws.
  check(throwsMissing(() => {
    const s = { a: xs[5] } satisfies { a?: number };
    console.log(s.a);
  }), "satisfies");
  check(throwsMissing(() => {
    const s = { p: { a: xs[5] } } satisfies { p: { a?: number } };
    console.log(s.p.a);
  }), "a nested member under satisfies");
  check(throwsMissing(() => {
    const s: { a?: number } = { ...{ a: xs[5] } };
    console.log(s.a);
  }), "a spread literal");
  check(throwsMissing(() => {
    const s = [xs[5]] satisfies (number | undefined)[];
    console.log(s[0]);
  }), "an array under satisfies");
  check(throwsMissing(() => {
    let a: number | undefined;
    let b: number;
    [a, b] = [xs[5], 1];
    console.log(a, b);
  }), "a destructuring assignment's array value");
  check(throwsMissing(() => {
    let a: number | undefined;
    ({ a } = { a: xs[5] });
    console.log(a);
  }), "a destructuring assignment's object value");
  check(throwsMissing(() => {
    const u: { a: number } | { a?: number; b: 1 } = { a: xs[5] };
    console.log(u);
  }), "a written local of a union TypeScript narrows by the literal");
  check(throwsMissing(() => {
    const { a }: { a?: number } = { a: xs[5] };
    console.log(a);
  }), "a written pattern, whose names TypeScript types by the literal");
  check(throwsMissing(() => {
    const [a]: (number | undefined)[] = [xs[5]];
    console.log(a);
  }), "a written array pattern");
  check(throwsMissing(() => console.log(picked({ a: xs[5] }))), "an argument of a union");
  check(throwsMissing(() => console.log(writtenUnion(xs))), "a written result of a union");
  check(throwsMissing(() => console.log({ a: xs[5] } as U)), "a cast to a union");
  check(throwsMissing(() => {
    const o: { p: U } = { p: { a: xs[5] } };
    console.log(o.p);
  }), "a union inside a written member");
  check(throwsMissing(() => console.log(new Field().p)), "a field of a union");
  return failures;
}
