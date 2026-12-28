export function count(...items: (string | number)[]): string {
  return `${items.length}:${items.join("")}`;
}
export function count__1(...items: string[]): string {
  return "";
}
export function count__2(...items: number[]): string {
  return "";
}

// A rest overload of an implementation with no rest parameter.
export function label(name: string | number, level?: number): string {
  return `${name}/${level}`;
}
export function label__1(name: string, ...levels: number[]): string {
  return "";
}
export function label__2(name: number): string {
  return "";
}

// A rest overload of an implementation that takes its first element.
export function join(first: string | number, second?: string | number, ...others: (string | number)[]): string {
  return `${first},${second},${others.length}`;
}
export function join__1(first: string, ...others: string[]): string {
  return "";
}
export function join__2(first: number, second: number, third: number): string {
  return "";
}

// Optional parameters of an implementation of a rest parameter alone.
export function passed(...items: unknown[]): number {
  return items.length;
}
export function passed__1(a: string, b?: number): number {
  return 0;
}
export function passed__2(a: number, b?: number, c?: number): number {
  return 0;
}

export function tail<T>(first: T, ...others: T[]): T[] {
  return others;
}
export function tail__1<T>(first: T, ...others: T[]): T[] {
  return others;
}
export function tail__2(first: boolean): boolean[] {
  return [];
}

export function pair(...items: (string | number)[]): string {
  return items.join("+");
}
export function pair__1(...items: [string]): string {
  return "";
}
export function pair__2(...items: [number, string?]): string {
  return "";
}
