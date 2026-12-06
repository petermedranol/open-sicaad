#!/bin/bash
# Crea schemas, rol de aplicación sin superusuario y base de pruebas.
# Se ejecuta solo en el primer arranque del volumen de datos.
set -euo pipefail

psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" \
  -v app_user="$APP_DB_USER" -v app_pass="$APP_DB_PASSWORD" -v test_db="$APP_DB_TEST" <<'SQL'
CREATE ROLE :"app_user" LOGIN PASSWORD :'app_pass' NOSUPERUSER NOCREATEDB NOCREATEROLE;
CREATE DATABASE :"test_db" OWNER :"app_user";
SQL

# Mismos schemas en la base principal y en la de pruebas.
for db in "$POSTGRES_DB" "$APP_DB_TEST"; do
  psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$db" -v app_user="$APP_DB_USER" <<'SQL'
GRANT ALL ON DATABASE :"DBNAME" TO :"app_user";
GRANT ALL ON SCHEMA public TO :"app_user";
CREATE SCHEMA acad AUTHORIZATION :"app_user";
CREATE SCHEMA rh   AUTHORIZATION :"app_user";
CREATE SCHEMA fin  AUTHORIZATION :"app_user";
CREATE SCHEMA core AUTHORIZATION :"app_user";
SQL
done
