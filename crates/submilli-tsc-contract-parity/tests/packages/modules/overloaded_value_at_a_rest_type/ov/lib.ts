export function label(name: string | number, level?: number): string {
  return `${name}/${level}`;
}
export function label__1(name: string, ...levels: number[]): string {
  return "";
}
export function label__2(name: number): string {
  return "";
}
export function at(name: string | number, level?: number, ...more: number[]): string {
  return `${name}/${level},${more.length}`;
}
export function at__1(name: string, ...levels: number[]): string {
  return "";
}
export function at__2(name: number): string {
  return "";
}
export function every(...names: string[]): string {
  return names.join();
}
export function every__1(first: string, ...names: string[]): string {
  return "";
}
export function every__2(): string {
  return "";
}
