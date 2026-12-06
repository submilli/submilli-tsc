export enum Color {
  Red,
  Green = 5,
}

export type Tree = { value: number; kids: Tree[] };

export type Label = "red" | "other";
