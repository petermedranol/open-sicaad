const LOCALE = 'es-MX';

function toDate(value: string | number): Date | null {
  const d = typeof value === 'number' ? new Date(value < 1e12 ? value * 1000 : value) : new Date(value);
  return Number.isNaN(d.getTime()) ? null : d;
}

/** "hace 2 min", "hace 3 h"… (es-MX). Si no es una fecha válida devuelve el texto tal cual. */
export function relativeTime(value: string | number, now: number = Date.now()): string {
  const d = toDate(value);
  if (!d) return String(value);
  const sec = Math.round((d.getTime() - now) / 1000);
  const abs = Math.abs(sec);
  const rtf = new Intl.RelativeTimeFormat(LOCALE, { numeric: 'auto', style: 'short' });
  if (abs < 45) return 'hace unos segundos';
  if (abs < 3600) return rtf.format(Math.round(sec / 60), 'minute');
  if (abs < 86400) return rtf.format(Math.round(sec / 3600), 'hour');
  if (abs < 86400 * 30) return rtf.format(Math.round(sec / 86400), 'day');
  return rtf.format(Math.round(sec / (86400 * 30)), 'month');
}

/** Fecha y hora local completa (es-MX) para el tooltip. */
export function fullDateTime(value: string | number): string {
  const d = toDate(value);
  return d ? new Intl.DateTimeFormat(LOCALE, { dateStyle: 'full', timeStyle: 'medium' }).format(d) : String(value);
}
