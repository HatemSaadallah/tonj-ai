/** `word` with its first letter upper-cased ("hard" → "Hard"). */
export function capitalize(word: string): string {
  return word.charAt(0).toUpperCase() + word.slice(1);
}
