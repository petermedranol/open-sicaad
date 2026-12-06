import { highlightParts } from './highlight';

describe('highlightParts', () => {
  it('marca coincidencias sin distinguir mayúsculas ni acentos', () => {
    expect(highlightParts('Sofía Gómez', 'gomez')).toEqual([{ text: 'Sofía ', match: false }, { text: 'Gómez', match: true }]);
    expect(highlightParts('Sofía', 'SOFIA')).toEqual([{ text: 'Sofía', match: true }]);
  });
  it('varias coincidencias y sin término', () => {
    expect(highlightParts('ana y ana', 'ana').filter((p) => p.match).length).toBe(2);
    expect(highlightParts('hola', '')).toEqual([{ text: 'hola', match: false }]);
    expect(highlightParts('hola', 'zzz')).toEqual([{ text: 'hola', match: false }]);
  });
  it('trata el texto como datos (el markup nunca se interpreta)', () => {
    const parts = highlightParts('<img src=x onerror=alert(1)>', 'img');
    expect(parts.map((p) => p.text).join('')).toBe('<img src=x onerror=alert(1)>');
  });
});
