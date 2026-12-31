export let count: number = 3;

export function pair<T>(value: T): [T, T] {
  return [value, value];
}

export const tag = "tag";
