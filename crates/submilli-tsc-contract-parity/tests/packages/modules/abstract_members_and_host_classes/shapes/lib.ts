export abstract class Shape {
  abstract area(): number;
  abstract get label(): string;
  abstract set label(text: string);

  describe(): string {
    return `${this.label}:${this.area()}`;
  }

  same<T>(value: T): T {
    return value;
  }

  cast<U>(value: unknown): U {
    return value as U;
  }
}

export abstract class Slot {
  abstract get held(): string | null;
  abstract set held(value: string | null);

  clear(): void {
    this.held = null;
  }
}

export class Unit extends Shape {
  area(): number {
    return 1;
  }

  get label(): string {
    return "unit";
  }

  set label(text: string) {}
}

export class Tally extends Map<string, number> {
  bumps: number = 0;

  bump(key: string): number {
    this.bumps = this.bumps + 1;
    const next = (this.get(key) ?? 0) + 1;
    this.set(key, next);
    return next;
  }

  override get size(): number {
    return super.size + 100;
  }
}

export function isTally(value: unknown): boolean {
  return value instanceof Tally;
}

export function isSet(value: unknown): boolean {
  return value instanceof Set;
}

export const mapClass: unknown = Map;
