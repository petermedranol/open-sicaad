-- Usuarios extra para `make e2e-real`: uno por prueba que muta estado (aislamiento).
-- Clonan a ana@example.org (misma contraseña, institución, plantel y accesos por menú). Idempotente: borra y recrea.
BEGIN;
DELETE FROM users WHERE email LIKE 'e2e.%@example.org';
DELETE FROM password_reset_tokens WHERE email LIKE 'e2e.%@example.org';
INSERT INTO users (institution_id, campus_id, name, email, password, password_changed_at)
  SELECT a.institution_id, a.campus_id, 'E2E ' || n.n, 'e2e.' || n.n || '@example.org', a.password, now()
  FROM users a, (VALUES ('reset'), ('enroll'), ('prefs1'), ('prefs2'), ('flyout1'), ('flyout2')) AS n(n)
  WHERE a.email = 'ana@example.org';
INSERT INTO menu_user_access (user_id, menu_id, access_level_id)
  SELECT u.id, m.menu_id, m.access_level_id FROM users u,
    (SELECT x.menu_id, x.access_level_id FROM menu_user_access x JOIN users a ON a.id = x.user_id WHERE a.email = 'ana@example.org') m
  WHERE u.email LIKE 'e2e.%@example.org';
INSERT INTO password_reset_tokens (email, token_hash, created_at)
  SELECT 'e2e.reset@example.org', token_hash, now() FROM password_reset_tokens WHERE email = 'ana@example.org';
COMMIT;
