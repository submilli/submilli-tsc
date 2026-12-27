const lines: string[] = [];

export function log(line: string): void {
  lines.push(line);
}

export function logged(): string {
  return lines.join(" ");
}
