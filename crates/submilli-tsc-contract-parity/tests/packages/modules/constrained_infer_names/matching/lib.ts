export type Texts<T> = T extends (infer U extends string)[] ? U : null;
export type Version<T> = T extends `v${infer N extends number}` ? N : null;
export type Tag<T> = T extends `#${infer N}` ? N : null;
export type Within<A, B extends A> = B;
export type Pair<T> = T extends [infer A, Within<infer A, infer B>] ? B : null;
export type Kept<X, Y> = X;
export type Label<T> = T extends Kept<string, infer U extends number> ? U : null;

// What a place implies stays where an alias forgets the place.
export type Text<T> = T extends Kept<string, `${infer N}`> ? N : null;
export type Rest<T> = T extends Kept<string, [...infer N]> ? N : null;
export type Any<T> = T extends Kept<string, infer N> ? N : null;
export type Held<T> = T extends [Kept<string, `${infer N}`>, infer N] ? N : null;
export type Beside<T, U> = [T, U] extends [infer M extends number, Kept<string, infer N>]
  ? [N, M]
  : null;

// Names that name each other, and names of the global scope.
export type Mutual<A extends { n: B }, B extends { n: A }> = [A, B];
export type Mutually<T> = T extends Mutual<infer A, infer B> ? B : null;
export type Shadow<T> = T extends [infer Array, Within<infer Array, infer Map>] ? Map : null;

// A constraint that names the mapped type's key, which the contract does
// not hold.
export type Entry<K, V extends { of: K }> = V;
export type Entries<T> = T extends { [P in keyof T]: Entry<P, infer V> } ? V : null;

export type Cut<T extends string | number> = `x${Exclude<T, string>}`;

export function same<T>(value: Text<T>): Text<T> {
  return value;
}

export function version<T extends string>(text: T, n: Version<T>): Version<T> {
  return n;
}

export class Cell<T> {
  value: Texts<T>;

  constructor(value: Texts<T>) {
    this.value = value;
  }

  get(): Texts<T> {
    return this.value;
  }
}
