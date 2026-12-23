function f(): string {
  return "f";
}

export function finalizer(key: string, value: number): void {}

export function one(): number {
  return 1;
}

export { f as "finalizer:argument" };
