import { fullDateTime, relativeTime } from './relative-time';

describe('relativeTime', () => {
  const now = Date.parse('2026-12-06T12:00:00Z');
  it('formatea en español', () => {
    expect(relativeTime('2026-12-06T11:58:00Z', now)).toMatch(/hace 2 min/);
    expect(relativeTime('2026-12-06T09:00:00Z', now)).toMatch(/hace 3 h/);
    expect(relativeTime('2026-12-06T11:59:50Z', now)).toBe('hace unos segundos');
    expect(relativeTime('2026-12-04T12:00:00Z', now)).toMatch(/anteayer|hace 2 d/);
  });
  it('tolera valores inválidos y epoch en segundos', () => {
    expect(relativeTime('ayer', now)).toBe('ayer');
    expect(relativeTime(Date.parse('2026-12-06T11:55:00Z') / 1000, now)).toMatch(/hace 5 min/);
    expect(fullDateTime('2026-12-06T12:00:00Z')).toMatch(/2026/);
  });
});
