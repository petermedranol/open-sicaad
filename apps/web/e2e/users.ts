import { createHmac } from 'node:crypto';

/** Modo real: cada prueba que muta estado usa su propio usuario sembrado (scripts/seed-e2e-extra.sql). */
export const real = (process.env['E2E_MODE'] ?? 'mock') === 'real';
export const PASSWORD = 'Password12345';
export const userFor = (name: string): string => (real ? `e2e.${name}@example.org` : 'ana@example.org');

/** TOTP (RFC 6238: SHA-1, 6 dígitos, 30 s) a partir del secreto base32 que devuelve /api/me/two-factor/enable. */
export function totp(secretBase32: string, at = Date.now()): string {
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
  let bits = '';
  for (const c of secretBase32.replace(/=+$/, '').replace(/\s/g, '').toUpperCase()) bits += alphabet.indexOf(c).toString(2).padStart(5, '0');
  const key = Buffer.from(bits.match(/.{8}/g)!.map((b) => parseInt(b, 2)));
  const counter = Buffer.alloc(8);
  counter.writeBigUInt64BE(BigInt(Math.floor(at / 30_000)));
  const h = createHmac('sha1', key).update(counter).digest();
  const o = h[h.length - 1] & 0xf;
  const n = ((h[o] & 0x7f) << 24) | (h[o + 1] << 16) | (h[o + 2] << 8) | h[o + 3];
  return String(n % 1_000_000).padStart(6, '0');
}

/** Espera al siguiente paso de 30 s (anti-replay: no se acepta dos veces el mismo paso). */
export const msToNextStep = (now = Date.now()): number => 30_000 - (now % 30_000) + 500;
