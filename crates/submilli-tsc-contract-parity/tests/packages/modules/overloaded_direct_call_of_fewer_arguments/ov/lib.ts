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
