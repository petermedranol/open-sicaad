//! `GET /api/users` (docs/users/03 + contrato de listas, spec 01 §10): alcance, estado, filtros por nivel,
//! búsqueda, orden y paginación.
mod common;

use common::*;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

fn emails(response: &TestResponse) -> Vec<String> {
    response.json()["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["email"].as_str().unwrap().to_owned())
        .collect()
}

async fn list(app: &Application, query: &str, session: &TestResponse) -> TestResponse {
    http_get(app, &format!("/api/users?per_page=50&{query}"), session).await
}

#[laravel::test]
async fn each_level_sees_only_its_scope(app: Application) -> laravel::Result<()> {
    campus_user("a1@example.org", "reader", 0).await?;
    campus_user("b1@example.org", "reader", 1).await?;
    user("whole@example.org", "reader").await?; // sin plantel: "toda la institución"
    foreign_user("f1@example.org", "reader").await?;

    let (_, op) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let seen = emails(&list(&app, "", &op).await);
    assert!(seen.contains(&"a1@example.org".to_owned()) && seen.contains(&"op@example.org".to_owned()));
    assert!(
        !seen
            .iter()
            .any(|e| ["b1@example.org", "whole@example.org", "f1@example.org"].contains(&e.as_str()))
    );

    let (_, sup) = actor(&app, "sup@example.org", "super_admin", None).await;
    let seen = emails(&list(&app, "", &sup).await);
    for expected in ["a1@example.org", "b1@example.org", "whole@example.org"] {
        assert!(seen.contains(&expected.to_owned()), "{expected}");
    }
    assert!(!seen.contains(&"f1@example.org".to_owned()));

    let (_, platform) = actor(&app, "pa@example.org", "platform_admin", None).await;
    assert!(emails(&list(&app, "", &platform).await).contains(&"f1@example.org".to_owned()));
    // Sin concesión en el menú: el alcance es vacío (y la ruta ya da 403).
    Ok(())
}

#[laravel::test]
async fn status_is_derived_and_deleted_users_are_hidden_unless_a_super_admin_asks(
    app: Application,
) -> laravel::Result<()> {
    let off = campus_user("off@example.org", "reader", 0).await?;
    let invited = campus_user("inv@example.org", "reader", 0).await?;
    let deleted = campus_user("del@example.org", "reader", 0).await?;
    campus_user("on@example.org", "reader", 0).await?;
    laravel::db::query!("UPDATE users SET is_active = false WHERE id = {off}")
        .update()
        .await?;
    laravel::db::query!("UPDATE users SET password = NULL, invited_at = now() WHERE id = {invited}")
        .update()
        .await?;
    laravel::db::query!("UPDATE users SET deleted_at = now(), is_active = false WHERE id = {deleted}")
        .update()
        .await?;

    let (_, sup) = actor(&app, "sup@example.org", "super_admin", None).await;
    let all = list(&app, "", &sup).await;
    all.assert_ok();
    let seen = emails(&all);
    assert!(
        !seen.contains(&"del@example.org".to_owned()),
        "eliminados ocultos por defecto"
    );
    let status_of = |email: &str| {
        all.json()["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["email"] == email)
            .unwrap()["status"]
            .clone()
    };
    assert_eq!(status_of("off@example.org"), "inactive");
    assert_eq!(status_of("inv@example.org"), "invited");
    assert_eq!(status_of("on@example.org"), "active");

    for (status, expected) in [
        ("active", "on@example.org"),
        ("inactive", "off@example.org"),
        ("invited", "inv@example.org"),
        ("deleted", "del@example.org"),
    ] {
        let response = list(&app, &format!("filter[status]={status}"), &sup).await;
        let found = emails(&response);
        // (el propio actor, super_admin activo, también aparece como activo)
        assert!(found.contains(&expected.to_owned()), "{status}: {found:?}");
        assert_eq!(
            found.len(),
            if status == "active" { 2 } else { 1 },
            "{status}: {found:?}"
        );
    }
    list(&app, "filter[status]=otro", &sup).await.assert_status(422);

    // "Eliminados" es solo super_admin+.
    let (_, admin) = actor(&app, "adm@example.org", "administrator", Some(0)).await;
    list(&app, "filter[status]=deleted", &admin).await.assert_status(422);
    assert!(!emails(&list(&app, "", &admin).await).contains(&"del@example.org".to_owned()));
    Ok(())
}

#[laravel::test]
async fn campus_and_institution_filters_need_their_level_and_are_checked_against_the_scope(
    app: Application,
) -> laravel::Result<()> {
    let (a, b) = campus_ids().await;
    campus_user("a1@example.org", "reader", 0).await?;
    campus_user("b1@example.org", "reader", 1).await?;
    let (institution, foreign_campus) = other_institution().await?;
    foreign_user("f1@example.org", "reader").await?;

    let (_, admin) = actor(&app, "adm@example.org", "administrator", Some(0)).await;
    list(&app, &format!("filter[campus_id]={a}"), &admin)
        .await
        .assert_status(422);
    list(&app, &format!("filter[institution_id]={institution}"), &admin)
        .await
        .assert_status(422);

    let (_, sup) = actor(&app, "sup@example.org", "super_admin", None).await;
    let only_b = list(&app, &format!("filter[campus_id]={b}"), &sup).await;
    assert_eq!(emails(&only_b), vec!["b1@example.org".to_owned()]);
    list(&app, &format!("filter[campus_id]={foreign_campus}"), &sup)
        .await
        .assert_status(404);
    list(&app, "filter[campus_id]=abc", &sup).await.assert_status(422);
    list(&app, &format!("filter[institution_id]={institution}"), &sup)
        .await
        .assert_status(422);

    let (_, platform) = actor(&app, "pa@example.org", "platform_admin", None).await;
    let foreign = list(&app, &format!("filter[institution_id]={institution}"), &platform).await;
    assert_eq!(emails(&foreign), vec!["f1@example.org".to_owned()]);
    list(&app, "filter[institution_id]=99999", &platform)
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn search_matches_name_or_email_and_escapes_wildcards(app: Application) -> laravel::Result<()> {
    for (email, name) in [
        ("ana.gomez@example.org", "Ana Gómez"),
        ("luis@example.org", "Luis 100% Real"),
        ("x@example.org", "Xavier"),
    ] {
        let id = campus_user(email, "reader", 0).await?;
        laravel::db::query!("UPDATE users SET name = {name} WHERE id = {id}")
            .update()
            .await?;
    }
    let (_, op) = actor(&app, "op@example.org", "operator", Some(0)).await;
    assert_eq!(
        emails(&list(&app, "search=gomez", &op).await),
        vec!["ana.gomez@example.org".to_owned()]
    );
    assert_eq!(
        emails(&list(&app, "search=LUIS%40", &op).await),
        vec!["luis@example.org".to_owned()]
    );
    // `%` y `_` son literales: "100%" encuentra a Luis y "%" solo no devuelve todo.
    assert_eq!(
        emails(&list(&app, "search=100%25", &op).await),
        vec!["luis@example.org".to_owned()]
    );
    assert!(emails(&list(&app, "search=%25real%25", &op).await).is_empty());
    assert_eq!(
        list(&app, &format!("search={}", "a".repeat(101)), &op)
            .await
            .status()
            .as_u16(),
        422
    );
    Ok(())
}

#[laravel::test]
async fn sort_pagination_and_parameters_follow_the_list_contract(app: Application) -> laravel::Result<()> {
    for (index, name) in ["Beto", "Ana", "Carla"].into_iter().enumerate() {
        let id = campus_user(&format!("u{index}@example.org"), "reader", 0).await?;
        laravel::db::query!("UPDATE users SET name = {name}, last_login_at = now() - make_interval(days => {index}::int) WHERE id = {id}")
            .update()
            .await?;
    }
    let (_, op) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let names = |response: &TestResponse| -> Vec<String> {
        response.json()["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let by_name = list(&app, "sort=name&dir=asc", &op).await;
    assert_eq!(&names(&by_name)[..3], ["Ana", "Beto", "Carla"]);
    let desc = names(&list(&app, "sort=name&dir=desc", &op).await);
    let at = |name: &str| desc.iter().position(|n| n == name).unwrap();
    assert!(at("Carla") < at("Beto") && at("Beto") < at("Ana"));
    for sort in ["email", "created_at", "last_login_at"] {
        list(&app, &format!("sort={sort}"), &op).await.assert_ok();
    }
    list(&app, "sort=password", &op).await.assert_status(422);
    list(&app, "dir=sideways", &op).await.assert_status(422);
    http_get(&app, "/api/users?per_page=7", &op).await.assert_status(422);
    http_get(&app, "/api/users?page=0", &op).await.assert_status(422);
    http_get(&app, "/api/users?filter[password]=x", &op)
        .await
        .assert_status(422);

    // Paginación: 4 usuarios visibles (3 + el operador), de 2 en 2 con per_page válido (5 por defecto).
    let page = http_get(&app, "/api/users?per_page=5", &op).await;
    page.assert_json_path("meta.page", 1)
        .assert_json_path("meta.per_page", 5)
        .assert_json_path("meta.total", 4)
        .assert_json_path("meta.last_page", 1);
    let beyond = http_get(&app, "/api/users?page=3", &op).await;
    beyond.assert_ok();
    assert!(beyond.json()["data"].as_array().unwrap().is_empty());
    assert_eq!(beyond.json()["meta"]["total"], 4);
    Ok(())
}

#[laravel::test]
async fn every_row_carries_can_computed_for_the_actor(app: Application) -> laravel::Result<()> {
    campus_user("r@example.org", "reader", 0).await?;
    let boss = campus_user("boss@example.org", "super_admin", 0).await?;
    let (admin_id, admin) = actor(&app, "adm@example.org", "administrator", Some(0)).await;
    let response = list(&app, "", &admin).await;
    let rows = response.json()["data"].as_array().unwrap().clone();
    let row = |email: &str| rows.iter().find(|r| r["email"] == email).unwrap().clone();
    // Sobre un lector: puede casi todo (no eliminar ni restaurar); sobre un super_admin: nada; sobre sí mismo: no auto-daño.
    assert_eq!(row("r@example.org")["can"]["deactivate"], true);
    assert_eq!(row("r@example.org")["can"]["delete"], false);
    assert!(
        row("boss@example.org")["can"]
            .as_object()
            .unwrap()
            .values()
            .all(|v| *v == false)
    );
    let own = &row("adm@example.org")["can"];
    assert_eq!(
        (
            own["edit_name"].clone(),
            own["deactivate"].clone(),
            own["revoke_sessions"].clone()
        ),
        (true.into(), false.into(), false.into())
    );
    let _ = (admin_id, boss);
    Ok(())
}
