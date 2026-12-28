export interface Box<T> {
  value: T;
}

export function box<T>(value: T, times?: number): Box<T> | Box<T>[] {
  return times === undefined ? { value } : [{ value }];
}
export function box__1<T>(value: T): Box<T> {
  return { value };
}
export function box__2<T>(value: T, times: number): Box<T>[] {
  return [];
}

export function key<K extends string, V>(name: K, value?: V): string {
  return `${name}=${value}`;
}
export function key__1<K extends string>(name: K): string {
  return "";
}
export function key__2<K extends string, V>(name: K, value: V): string {
  return "";
}

// The second signature alone is generic.
export function either<T>(value: string | T[], at?: number): string | T | undefined {
  return typeof value === "string" ? value + "!" : value[at ?? 0];
}
export function either__1(value: string): string {
  return "";
}
export function either__2<T>(value: T[], at: number): T | undefined {
  return undefined;
}

export function load<T>(value: unknown, wrapped?: boolean): T {
  return (wrapped === true ? [value] : value) as T;
}
export function load__1<T>(value: unknown): T {
  return value as T;
}
export function load__2<T>(value: unknown, wrapped: boolean): T {
  return value as T;
}

// The first signature has not the second's own type parameter.
export function last<A, B>(first: unknown, second?: unknown): A | B {
  return second === undefined ? (first as A) : (second as B);
}
export function last__1<A>(first: unknown): A {
  return first as A;
}
export function last__2<A, B>(first: unknown, second: unknown): B {
  return second as B;
}
