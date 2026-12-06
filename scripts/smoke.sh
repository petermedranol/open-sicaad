#!/usr/bin/env bash
# Prueba de humo: Laravel -> cola -> Postgres/Valkey -> Rust, vía Caddy.
set -euo pipefail
BASE="http://localhost:${PORT:-8100}"
DC="${DC:-docker compose}"
CURL=(curl -fsS --max-time 5)

echo "1) $BASE/api/health"
health=$("${CURL[@]}" "$BASE/api/health"); echo "   $health"
for k in app postgres redis core; do
  echo "$health" | grep -q "\"$k\":\"ok\"" || { echo "FAIL: $k no está ok"; exit 1; }
done

echo "2) $BASE/core/health"
core=$("${CURL[@]}" "$BASE/core/health"); echo "   $core"
echo "$core" | grep -q '"status":"ok"' || { echo "FAIL: core/health"; exit 1; }

echo "3) POST $BASE/api/demo/jobs (con CSRF)"
# La API es del grupo web (sesión + CSRF): primero la cookie XSRF y luego el POST con X-XSRF-TOKEN.
JAR=$(mktemp); trap 'rm -f "$JAR"' EXIT
"${CURL[@]}" -c "$JAR" -o /dev/null "$BASE/sanctum/csrf-cookie"
XSRF=$(awk '$6=="XSRF-TOKEN"{print $7}' "$JAR" | sed 's/%3D/=/g')
ref=$("${CURL[@]}" -b "$JAR" -H "X-XSRF-TOKEN: $XSRF" -H 'Accept: application/json' -X POST "$BASE/api/demo/jobs" | sed -E 's/.*"ref":"([^"]+)".*/\1/')
echo "   ref=$ref"
[[ "$ref" =~ ^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$ ]] \
  || { echo "FAIL: ref no es un UUID"; exit 1; }

# Busca ese ref exacto en el JSON (jq si existe; si no, grep del par "ref":"<uuid>").
has_ref() {
  if command -v jq >/dev/null 2>&1; then
    jq -e --arg r "$ref" 'any(.[]; .payload.ref == $r)' >/dev/null
  else
    grep -qF "\"ref\":\"$ref\""
  fi
}
start=$(date +%s); found=0
for _ in $(seq 1 20); do
  if "${CURL[@]}" "$BASE/core/events/latest" | has_ref; then
    echo "   evento visible en /core/events/latest tras $(( $(date +%s) - start )) s"
    found=1; break
  fi
  sleep 0.5
done
[ "$found" = 1 ] || { echo "FAIL: el evento no apareció en 10 s"; exit 1; }
$DC logs core --no-log-prefix --tail=100 | grep "pubsub message received" | grep -qF "$ref" \
  || { echo "FAIL: mensaje pub/sub no aparece en logs de core"; exit 1; }
echo "   mensaje pub/sub presente en logs de core"
echo "SMOKE OK"
