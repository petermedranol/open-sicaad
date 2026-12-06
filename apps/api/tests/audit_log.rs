mod common;

use app::audit::{self, Record};
use app::auth::accounts::{self, Actor, Outcome};
use app::auth::seed::{grant, grant_all};
use common::*;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

// Reglas 8, 9, 22, 23 y 25 (historial): auditoría genérica.

fn user_json(name: &str, institution: i64, campus: Option<i64>) -> Value {
    json!({ "name": name, "email": "a@example.org", "institution_id": institution, "campus_id": campus, "is_active": true })
}

async fn rows(entity_id: i64) -> Vec<(String, Value, Value, Option<i64>, Option<i64>, Option<i64>)> {
    let rows = laravel::db::query!(
        "SELECT action, changes::text AS changes, meta::text AS meta, institution_id, campus_id, origin_campus_id \
         FROM audit_logs WHERE entity_id = {entity_id} ORDER BY id"
    )
    .select()
    .await
    .unwrap();
    rows.into_iter()
        .map(|row| {
            (
                row.try_get::<String>("action").unwrap(),
                serde_json::from_str(&row.try_get::<String>("changes").unwrap()).unwrap(),
                serde_json::from_str(&row.try_get::<String>("meta").unwrap()).unwrap(),
                row.try_get("institution_id").unwrap(),
                row.try_get("campus_id").unwrap(),
                row.try_get("origin_campus_id").unwrap(),
            )
        })
        .collect()
}

// Regla 8: solo los campos de la lista blanca que cambiaron; alcance del registro auditado.
#[laravel::test]
async fn record_keeps_only_changed_whitelisted_fields_and_the_audited_scope(_app: Application) -> laravel::Result<()> {
    let (institution, campus, _) = app::auth::seed::demo_institution().await?;
    let actor = user("actor@example.org", "administrator").await?;
    let before = user_json("Ana", institution, Some(campus));
    let mut after = user_json("Ana María", institution, Some(campus));
    after["password"] = json!("Sup3r-Secreta-Clave"); // nunca debe llegar a la base
    audit::record(Record {
        actor: Some(actor),
        entity_type: "user",
        entity_id: 42,
        action: "updated",
        before: &before,
        after: &after,
        fields: &["name", "email"],
        meta: Value::Null,
        ip: Some("203.0.113.9"),
    })
    .await?;
    let stored = rows(42).await;
    assert_eq!(stored.len(), 1);
    let (action, changes, meta, inst, camp, origin) = &stored[0];
    assert_eq!(action, "updated");
    assert_eq!(changes, &json!({ "name": ["Ana", "Ana María"] })); // email no cambió: no aparece
    assert_eq!(meta, &json!({}));
    assert_eq!((*inst, *camp, *origin), (Some(institution), Some(campus), None));
    let everything = laravel::db::query!(
        "SELECT string_agg(changes::text || meta::text || coalesce(ip::text, ''), ' ') FROM audit_logs"
    )
    .scalar::<String>()
    .await?
    .unwrap();
    assert!(!everything.contains("Sup3r") && !everything.contains("password"));

    // Una actualización sin cambios no deja registro.
    audit::record(Record {
        actor: Some(actor),
        entity_type: "user",
        entity_id: 43,
        action: "updated",
        before: &before,
        after: &before,
        fields: &["name", "email"],
        meta: Value::Null,
        ip: None,
    })
    .await?;
    assert!(rows(43).await.is_empty());

    // Alta: todo es [null, valor].
    audit::record(Record {
        actor: None,
        entity_type: "user",
        entity_id: 44,
        action: "created",
        before: &Value::Null,
        after: &before,
        fields: &["name", "institution_id", "campus_id", "is_active"],
        meta: Value::Null,
        ip: None,
    })
    .await?;
    let created = &rows(44).await[0];
    assert_eq!(created.1["name"], json!([null, "Ana"]));
    assert_eq!(created.1["is_active"], json!([null, true]));
    Ok(())
}

// Regla 23: listas blancas tipadas por entidad y acción para changes y meta; estricta.
#[laravel::test]
async fn the_whitelists_are_strict_typed_and_per_entity_and_action(_app: Application) -> laravel::Result<()> {
    let before = user_json("Ana", 1, Some(1));
    let after = user_json("Ana M", 1, Some(1));
    let base = |entity_type: &'static str, action: &'static str, fields: &'static [&'static str], meta: Value| {
        build(entity_type, action, fields, meta)
    };
    fn build(
        entity_type: &'static str,
        action: &'static str,
        fields: &'static [&'static str],
        meta: Value,
    ) -> Result<(Value, Value), String> {
        let (before, after) = (
            json!({ "name": "Ana", "password": "x", "is_active": true, "level": "reader" }),
            json!({ "name": "Ana M", "password": "y", "is_active": false, "level": 3 }),
        );
        audit::build(&Record {
            actor: None,
            entity_type,
            entity_id: 1,
            action,
            before: &before,
            after: &after,
            fields,
            meta,
            ip: None,
        })
    }
    let _ = (&before, &after);
    // Campos fuera de la lista (contraseña, hash, secretos): error.
    for field in [
        "password",
        "password_hash",
        "two_factor_secret",
        "token",
        "remember_token",
    ] {
        let fields: &'static [&'static str] = Box::leak(vec![field].into_boxed_slice());
        assert!(base("user", "updated", fields, Value::Null).is_err(), "{field}");
    }
    // Un campo válido para otra acción no vale en esta.
    assert!(base("user", "updated", &["is_active"], Value::Null).is_err());
    assert!(base("user", "deactivated", &["is_active"], Value::Null).is_ok());
    assert!(base("user", "deactivated", &["name"], Value::Null).is_err());
    // Entidad o acción desconocida.
    assert!(base("secreto", "updated", &["name"], Value::Null).is_err());
    assert!(base("user", "inventada", &["name"], Value::Null).is_err());
    // El tipo importa: `level` es texto en `access.changed`.
    assert!(base("access", "changed", &["level"], json!({ "menu_key": "dashboard" })).is_err()); // after.level es 3
    // meta: solo claves y tipos de la acción.
    assert!(base("access", "granted", &[], json!({ "menu_key": "dashboard" })).is_ok());
    assert!(base("access", "granted", &[], json!({ "menu_key": 5 })).is_err());
    assert!(base("access", "granted", &[], json!({ "password": "x" })).is_err());
    assert!(base("user", "updated", &["name"], json!({ "menu_key": "dashboard" })).is_err());
    assert!(base("user", "sessions_closed", &[], json!({ "count": 3 })).is_ok());
    assert!(base("user", "sessions_closed", &[], json!({ "count": "tres" })).is_err());
    assert!(base("user", "updated", &["name"], json!("no-objeto")).is_err());
    // Texto demasiado largo.
    let long = "x".repeat(300);
    let (b, a) = (json!({ "name": "a" }), json!({ "name": long }));
    assert!(
        audit::build(&Record {
            actor: None,
            entity_type: "user",
            entity_id: 1,
            action: "updated",
            before: &b,
            after: &a,
            fields: &["name"],
            meta: Value::Null,
            ip: None
        })
        .is_err()
    );
    Ok(())
}

#[laravel::test]
async fn a_rejected_record_leaves_nothing_and_errors(_app: Application) -> laravel::Result<()> {
    let before = user_json("Ana", 1, Some(1));
    let result = audit::record(Record {
        actor: None,
        entity_type: "user",
        entity_id: 77,
        action: "updated",
        before: &before,
        after: &user_json("Otra", 1, Some(1)),
        fields: &["password"],
        meta: Value::Null,
        ip: None,
    })
    .await;
    assert!(result.is_err());
    assert!(rows(77).await.is_empty());
    Ok(())
}

// Regla 9 + 22 + 25 (historial): contrato de listas, tipo desconocido, menú por tipo, alcance histórico.
#[laravel::test]
async fn history_endpoint_follows_the_list_contract_and_the_type_menu(app: Application) -> laravel::Result<()> {
    let (institution, a, b) = app::auth::seed::demo_institution().await?;
    let target = campus_user("target@example.org", "reader", 0).await?;
    let admin = user("admin@example.org", "administrator").await?; // sin plantel
    grant(admin, "settings.users", "administrator").await?;
    let reader = campus_user("reader@example.org", "reader", 0).await?;
    let _ = (admin, reader);
    for index in 0..7 {
        audit::record(Record {
            actor: Some(admin),
            entity_type: "user",
            entity_id: target,
            action: "updated",
            before: &user_json(&format!("N{index}"), institution, Some(a)),
            after: &user_json(&format!("N{}", index + 1), institution, Some(a)),
            fields: &["name"],
            meta: Value::Null,
            ip: None,
        })
        .await?;
        app.travel(1.seconds());
    }
    let session = signed_in(&app, "reader@example.org").await;
    let path = format!("/api/audit/user/{target}");

    // Contrato: data + meta; 5 por página por defecto, orden created_at desc.
    let first = app.get(&path).with_cookies_from(&session).await;
    first.assert_ok();
    let body = first.json();
    assert_eq!(
        body["meta"],
        json!({ "page": 1, "per_page": 5, "total": 7, "last_page": 2 })
    );
    let data = body["data"].as_array().unwrap();
    assert_eq!(data.len(), 5);
    assert_eq!(data[0]["changes"]["name"], json!(["N6", "N7"])); // el más reciente primero
    assert_eq!(data[0]["action"], "updated");
    assert_eq!(data[0]["actor"]["id"], admin);
    assert_eq!(data[0]["actor"]["name"], "Usuario de prueba");
    assert!(data[0]["id"].is_i64() && data[0]["created_at"].as_str().unwrap().ends_with('Z'));
    let second = app
        .get(format!("{path}?page=2"))
        .with_cookies_from(&session)
        .await
        .json();
    assert_eq!(second["data"].as_array().unwrap().len(), 2);
    assert_eq!(
        app.get(format!("{path}?per_page=10&sort=created_at&dir=asc"))
            .with_cookies_from(&session)
            .await
            .json()["data"][0]["changes"]["name"],
        json!(["N0", "N1"])
    );
    // Filtro por acción y valores fuera de lista: 422.
    assert_eq!(
        app.get(format!("{path}?filter[action]=created"))
            .with_cookies_from(&session)
            .await
            .json()["meta"]["total"],
        0
    );
    for bad in [
        "page=0",
        "page=x",
        "per_page=7",
        "per_page=100",
        "sort=changes",
        "dir=up",
        "filter[meta]=1",
        "filter[%5Bx]=1",
    ] {
        app.get(format!("{path}?{bad}"))
            .with_cookies_from(&session)
            .await
            .assert_status(422);
    }

    // Tipo desconocido: 404.
    app.get(format!("/api/audit/inventado/{target}"))
        .with_cookies_from(&session)
        .await
        .assert_not_found();
    // Menú y mínimo por tipo: user -> settings.users (reader pasa); access -> settings.accesses (reader en users no pasa).
    app.get(format!("/api/audit/access/{target}"))
        .with_cookies_from(&session)
        .await
        .assert_forbidden();
    let access_reader = campus_user("ar@example.org", "reader", 0).await?;
    grant(access_reader, "settings.accesses", "reader").await?;
    let session2 = signed_in(&app, "ar@example.org").await;
    audit::record(Record {
        actor: Some(admin),
        entity_type: "access",
        entity_id: target,
        action: "granted",
        before: &json!({ "institution_id": institution, "campus_id": a, "level": null }),
        after: &json!({ "institution_id": institution, "campus_id": a, "level": "reader" }),
        fields: &["level"],
        meta: json!({ "menu_key": "dashboard" }),
        ip: None,
    })
    .await?;
    app.get(format!("/api/audit/access/{target}"))
        .with_cookies_from(&session2)
        .await
        .assert_ok();
    app.get(&path).with_cookies_from(&session2).await.assert_ok(); // también tiene reader en settings.users (campus_user)
    // Sin sesión: 401.
    app.get(&path).await.assert_unauthorized();
    let _ = b;
    Ok(())
}

#[laravel::test]
async fn history_is_filtered_by_the_stored_scope_and_a_transfer_needs_both_ends(
    app: Application,
) -> laravel::Result<()> {
    let (institution, a, b) = app::auth::seed::demo_institution().await?;
    let platform = bare("platform@example.org", None).await?;
    grant_all(platform, "platform_admin").await?;
    let sup = bare("sup@example.org", None).await?;
    grant(sup, "settings.users", "super_admin").await?;
    let target = campus_user("target@example.org", "reader", 0).await?;
    let reader_a = campus_user("reader.a@example.org", "reader", 0).await?;
    let reader_b = campus_user("reader.b@example.org", "reader", 1).await?;
    let foreign = foreign_user("foreign@example.org", "reader").await?;
    let _ = (reader_a, reader_b, foreign);

    // Vida del registro: alta en A -> traslado A->B (con el servicio real) -> edición en B.
    audit::record(Record {
        actor: Some(platform),
        entity_type: "user",
        entity_id: target,
        action: "created",
        before: &Value::Null,
        after: &user_json("Ana", institution, Some(a)),
        fields: &["name"],
        meta: Value::Null,
        ip: None,
    })
    .await?;
    app.travel(1.seconds());
    let outcome = accounts::transfer(Actor::trusted(platform), target, institution, Some(b)).await?;
    assert_eq!(outcome, Outcome::Done);
    app.travel(1.seconds());
    audit::record(Record {
        actor: Some(platform),
        entity_type: "user",
        entity_id: target,
        action: "updated",
        before: &user_json("Ana", institution, Some(b)),
        after: &user_json("Ana B", institution, Some(b)),
        fields: &["name"],
        meta: Value::Null,
        ip: None,
    })
    .await?;
    let stored = rows(target).await;
    assert_eq!(
        stored.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        ["created", "transferred", "updated"]
    );
    // El traslado guarda destino (B) y origen (A).
    assert_eq!((stored[1].4, stored[1].5), (Some(b), Some(a)));

    let path = format!("/api/audit/user/{target}");
    let actions = |response: Value| -> Vec<String> {
        response["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["action"].as_str().unwrap().to_owned())
            .collect()
    };
    // Lector del plantel A: solo lo registrado en A (no el traslado, que toca B; no lo posterior en B). Total filtrado.
    let session = signed_in(&app, "reader.a@example.org").await;
    let body = app.get(&path).with_cookies_from(&session).await.json();
    assert_eq!(actions(body.clone()), ["created"]);
    assert_eq!(body["meta"]["total"], 1);
    // Lector del plantel B: solo lo posterior; el traslado necesita origen Y destino.
    let session = signed_in(&app, "reader.b@example.org").await;
    let body = app.get(&path).with_cookies_from(&session).await.json();
    assert_eq!(actions(body.clone()), ["updated"]);
    assert_eq!(body["meta"]["total"], 1);
    // super_admin de la institución (todos los planteles) ve todo, también el traslado.
    let (_, _, sup_session) = enroll_two_factor(&app, "sup@example.org").await;
    let body = app.get(&path).with_cookies_from(&sup_session).await.json();
    assert_eq!(actions(body.clone()), ["updated", "transferred", "created"]);
    assert_eq!(body["meta"]["total"], 3);
    // Otra institución: fuera de alcance, 404 (ni filas ni registro visible).
    let session = signed_in(&app, "foreign@example.org").await;
    app.get(&path).with_cookies_from(&session).await.assert_not_found();
    // Sin filas visibles: 404 UNIFORME, sea un registro dentro del alcance sin eventos o uno inexistente.
    let quiet = campus_user("quiet@example.org", "reader", 0).await?;
    let session = signed_in(&app, "reader.a@example.org").await;
    app.get(format!("/api/audit/user/{quiet}"))
        .with_cookies_from(&session)
        .await
        .assert_not_found();
    app.get("/api/audit/user/999999")
        .with_cookies_from(&session)
        .await
        .assert_not_found();
    // La visibilidad se decide ANTES de filtrar: con historial accesible, un filtro sin coincidencias da 200 vacío
    // (igual que cuando la cuenta estaba en el plantel A), no 404.
    let filtered = app
        .get(format!("{path}?filter[action]=deleted"))
        .with_cookies_from(&session)
        .await;
    filtered.assert_ok();
    assert_eq!(filtered.json()["meta"]["total"], 0);
    Ok(())
}

// Regla 22/23: un traslado exige origen y destino completos; si no, error (y rollback).
#[laravel::test]
async fn a_transfer_event_needs_both_complete_ends(_app: Application) -> laravel::Result<()> {
    let (institution, a, b) = app::auth::seed::demo_institution().await?;
    let complete_a = json!({ "institution_id": institution, "campus_id": a });
    let complete_b = json!({ "institution_id": institution, "campus_id": b });
    let no_campus = json!({ "institution_id": institution, "campus_id": null });
    let missing_institution = json!({ "campus_id": a });
    let missing_campus_key = json!({ "institution_id": institution });
    let record = |before: &Value, after: &Value| {
        audit::build(&Record {
            actor: None,
            entity_type: "user",
            entity_id: 1,
            action: "transferred",
            before,
            after,
            fields: &["institution_id", "campus_id"],
            meta: Value::Null,
            ip: None,
        })
    };
    assert!(record(&complete_a, &complete_b).is_ok());
    assert!(record(&complete_a, &no_campus).is_ok()); // sin plantel es un extremo completo (campus null)
    assert!(record(&missing_institution, &complete_b).is_err());
    assert!(record(&complete_a, &missing_campus_key).is_err());
    assert!(record(&Value::Null, &complete_b).is_err());
    // Y por la vía real: nada queda guardado.
    let failed = audit::record(Record {
        actor: None,
        entity_type: "user",
        entity_id: 321,
        action: "transferred",
        before: &missing_institution,
        after: &complete_b,
        fields: &["campus_id"],
        meta: Value::Null,
        ip: None,
    })
    .await;
    assert!(failed.is_err());
    assert!(rows(321).await.is_empty());
    Ok(())
}

// Reglas 3, 10 y 24 en un listado HTTP real: selectores por nivel, search y page.
#[laravel::test]
async fn history_selectors_search_and_page_limits_over_http(app: Application) -> laravel::Result<()> {
    let (institution, a, b) = app::auth::seed::demo_institution().await?;
    let (other, other_campus) = other_institution().await?;
    let platform = bare("platform@example.org", None).await?;
    grant_all(platform, "platform_admin").await?;
    let sup = bare("sup@example.org", None).await?;
    grant(sup, "settings.users", "super_admin").await?;
    let target = campus_user("target@example.org", "reader", 0).await?;
    let reader = campus_user("reader@example.org", "reader", 0).await?;
    let _ = reader;
    for (campus, name) in [(a, "Ana"), (b, "Ana B")] {
        audit::record(Record {
            actor: Some(platform),
            entity_type: "user",
            entity_id: target,
            action: "updated",
            before: &user_json("X", institution, Some(campus)),
            after: &user_json(name, institution, Some(campus)),
            fields: &["name"],
            meta: Value::Null,
            ip: None,
        })
        .await?;
    }
    let path = format!("/api/audit/user/{target}");
    let (_, _, sup_session) = enroll_two_factor(&app, "sup@example.org").await;
    let (_, _, platform_session) = enroll_two_factor(&app, "platform@example.org").await;
    let reader_session = signed_in(&app, "reader@example.org").await;

    // search: no aplica al historial -> 422 (incluso vacío); page fuera de tope o mal formada -> 422.
    for bad in ["search=ana", "search=", "page=1000001", "page=0"] {
        app.get(format!("{path}?{bad}"))
            .with_cookies_from(&reader_session)
            .await
            .assert_status(422);
    }
    app.get(format!("{path}?page=1000000"))
        .with_cookies_from(&reader_session)
        .await
        .assert_ok();

    // reader (plantel A): cualquier selector -> 422, aunque sea su propio plantel o institución.
    for bad in [
        format!("campus_id={a}"),
        format!("institution_id={institution}"),
        "campus_id=abc".to_owned(),
    ] {
        app.get(format!("{path}?{bad}"))
            .with_cookies_from(&reader_session)
            .await
            .assert_status(422);
    }
    // super_admin: campus_id sí (restringe filas Y total); institution_id no (422); campus ajeno -> 404.
    let only_b = app
        .get(format!("{path}?campus_id={b}"))
        .with_cookies_from(&sup_session)
        .await;
    only_b.assert_ok();
    assert_eq!(only_b.json()["meta"]["total"], 1);
    assert_eq!(only_b.json()["data"][0]["changes"]["name"], json!(["X", "Ana B"]));
    assert_eq!(
        app.get(&path).with_cookies_from(&sup_session).await.json()["meta"]["total"],
        2
    );
    app.get(format!("{path}?institution_id={institution}"))
        .with_cookies_from(&sup_session)
        .await
        .assert_status(422);
    app.get(format!("{path}?campus_id={other_campus}"))
        .with_cookies_from(&sup_session)
        .await
        .assert_not_found();
    // platform_admin: ambos selectores; otra institución existente -> sin filas visibles (404 uniforme).
    let both = app
        .get(format!("{path}?institution_id={institution}&campus_id={a}"))
        .with_cookies_from(&platform_session)
        .await;
    both.assert_ok();
    assert_eq!(both.json()["meta"]["total"], 1);
    app.get(format!("{path}?institution_id={other}"))
        .with_cookies_from(&platform_session)
        .await
        .assert_not_found();
    app.get(format!("{path}?institution_id=999999"))
        .with_cookies_from(&platform_session)
        .await
        .assert_not_found();
    Ok(())
}
