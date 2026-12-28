export function check(value: string | number, name?: string): string {
  if (typeof value === "number") {
    throw new RangeError(`${name ?? "value"} is ${value}`);
  }
  return value;
}
export function check__1(value: string): string {
  return "";
}
export function check__2(value: number): string {
  return "";
}
export function check__3(value: number, name: string): string {
  return "";
}
