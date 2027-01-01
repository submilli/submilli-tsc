// result: 0,1,none,0,1,ok:3,err:bad,0,7,0,x
// `never` as a type argument, which names a container of no values or an
// outcome that does not happen (row `never-type-argument`, O-255): of a
// `Record`, an array, a `Map`, a generic alias, a call, a class and an
// instantiation expression. PRF-052.
type Result<T, E> = { readonly ok: true; readonly value: T } | { readonly ok: false; readonly error: E };
function ok<T>(value: T): Result<T, never> { return { ok: true, value }; }
function err<E>(error: E): Result<never, E> { return { ok: false, error }; }
function show(r: Result<number, string>): string {
  return r.ok ? "ok:" + String(r.value) : "err:" + r.error;
}
class Box<T> {
  readonly held: T[] = [];
  size(): number { return this.held.length; }
}
function first<T>(xs: readonly T[]): T | undefined { return xs.length > 0 ? xs[0] : undefined; }
function count<T>(xs: readonly T[], base: number): number { return xs.length + base; }
function main(): string {
  const none: Record<string, never> = {};
  const one: Record<string, number> = { a: 1 };
  const xs: Array<never> = [];
  const m = new Map<string, never>();
  const empty = count<never>;
  const wider: readonly string[] = xs;
  return [
    String(Object.keys(none).length), String(Object.keys(one).length),
    first<never>(xs) === undefined ? "none" : "some",
    String(m.size), String(count<never>([], 1)),
    show(ok(3)), show(err("bad")),
    String(new Box<never>().size()), String(empty([], 7)),
    String(new Map<string, never[]>().size), [...wider, "x"].join("|"),
  ].join(",");
}
