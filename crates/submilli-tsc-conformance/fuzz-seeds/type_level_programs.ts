// Types that compute: conditional, mapped, recursive, template literal and variadic ones.
type Split<S extends string, D extends string> = S extends `${infer H}${D}${infer T}` ? [H, ...Split<T, D>] : [S];
type DeepReadonly<T> = T extends (...a: any[]) => any ? T : { readonly [K in keyof T]: DeepReadonly<T[K]> };
type Getters<T> = { [K in keyof T & string as `get${Capitalize<K>}`]-?: () => T[K] };
type Last<T extends readonly unknown[]> = T extends readonly [...infer _, infer L extends number | string] ? L : never;
type Tree<T> = { value: T; children?: Tree<T>[] } | null;
type Fn = { (a: number): string; new (a: string): Date; readonly tag: unique symbol; -readonly [K in "a"]: 1 };
type Distribute<U> = U extends unknown ? U[] : never;
type Args<F> = F extends (this: infer X, a: infer A, ...rest: infer R) => infer Z ? { X: X; A: A; R: R; Z: Z } : 0;
interface Chain<T, E = never> { map<U>(f: (x: T) => U): Chain<U, E>; or<F>(this: Chain<T, E>, f: F): Chain<T | F, E | F> }
const parts: Split<"a.b.c", "."> = ["a", "b", "c"];
const last: Last<[1, "x"]> = "x";
const tree: DeepReadonly<Tree<number>> = { value: 1, children: [{ value: 2 }, null] };
function pick<const T extends readonly unknown[], K extends keyof T>(t: T, k: K): T[K] { return t[k]; }
function isTree<T>(x: unknown, of: (y: unknown) => y is T): x is Tree<T> { return x === null || (typeof x === "object" && "value" in x && of(x.value)); }
function check(x: unknown): asserts x is string { if (typeof x !== "string") throw new TypeError("no"); }
function main(): string { const u: unknown = parts[0]; check(u); return u + last + String(tree?.value) + pick(["a", 1], 0); }
