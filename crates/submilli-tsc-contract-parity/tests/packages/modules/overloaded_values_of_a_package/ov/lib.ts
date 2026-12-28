export function parse(text: string, radix?: number): number {
  return Number.parseInt(text, radix ?? 10);
}
export function parse__1(text: string): number {
  return 0;
}
export function parse__2(text: string, radix: number): number {
  return 0;
}

export function format(v: string | number): number | string {
  return typeof v === "string" ? v.length : "#" + String(v);
}
export function format__1(v: string): number {
  return 0;
}
export function format__2(v: number): string {
  return "";
}

export function log(text: string, echo?: boolean): void | string {
  return echo === true ? "echo:" + text : undefined;
}
export function log__1(text: string): void {}
export function log__2(text: string, echo: boolean): string {
  return "";
}

export function isText(v: unknown, strict?: boolean): boolean {
  return typeof v === "string" && (strict !== true || v.length > 0);
}
export function isText__1(v: unknown): v is string {
  return typeof v === "string";
}
export function isText__2(v: unknown, strict: boolean): boolean {
  return true;
}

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
