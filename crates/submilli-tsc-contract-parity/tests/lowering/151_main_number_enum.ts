// result: 5
// `main` returns a member of a script's number enum.
enum Color {
  Red,
  Green = 5,
}
function main(): Color {
  return Color.Green;
}
