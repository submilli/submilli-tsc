export enum Level {
  Low = 1,
  High = 2,
}
export enum Tone {
  Warm = "warm",
  Cold = "cold",
}
export function low(): Level {
  return Level.Low;
}
