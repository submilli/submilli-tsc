export function f<T>(x: T & { a: number }): T & { a: number } { return x; }
export function n<T>(x: T & { a: number }): number { return x.a; }
export interface Box<T> { v: T & { a: number } }
export function box<T>(v: T & { a: number }): Box<T> { return { v }; }
