const seen: string[] = [];

export function finalizer(key: string, value: number): void {
  seen.push(`${key}=${value}`);
}

export function drained(): string {
  return seen.join(";");
}

export function start(name: string): string {
  return `run ${name}`;
}
