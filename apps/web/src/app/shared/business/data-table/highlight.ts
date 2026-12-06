export interface TextPart {
  text: string;
  match: boolean;
}

const norm = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/**
 * Parte `text` en tramos que coinciden o no con `term` (sin acentos ni mayúsculas).
 * Devuelve datos, no HTML: la plantilla pinta cada tramo como texto (`<mark>` para coincidencias),
 * así que nunca se interpreta markup del dato (sin XSS por construcción).
 */
export function highlightParts(text: string, term: string | null | undefined): TextPart[] {
  const t = (term ?? '').trim();
  if (!t || !text) return [{ text, match: false }];
  // NFD puede cambiar la longitud: se compara carácter a carácter sobre una versión sin marcas con mapa de índices.
  const chars = Array.from(text);
  const folded: string[] = chars.map((c) => norm(c));
  const flat = folded.join('');
  const needle = norm(t);
  const starts: number[] = []; // índice en `chars` por cada carácter de `flat`
  for (const [i, f] of folded.entries()) starts.push(...Array<number>(f.length).fill(i));
  const ranges: [number, number][] = [];
  let from = 0;
  for (;;) {
    const at = flat.indexOf(needle, from);
    if (at === -1 || needle.length === 0) break;
    const a = starts[at];
    const b = starts[at + needle.length - 1] + 1;
    if (ranges.length && a < ranges[ranges.length - 1][1]) ranges[ranges.length - 1][1] = Math.max(b, ranges[ranges.length - 1][1]);
    else ranges.push([a, b]);
    from = at + needle.length;
  }
  if (!ranges.length) return [{ text, match: false }];
  const parts: TextPart[] = [];
  let cur = 0;
  for (const [a, b] of ranges) {
    if (a > cur) parts.push({ text: chars.slice(cur, a).join(''), match: false });
    parts.push({ text: chars.slice(a, b).join(''), match: true });
    cur = b;
  }
  if (cur < chars.length) parts.push({ text: chars.slice(cur).join(''), match: false });
  return parts;
}
