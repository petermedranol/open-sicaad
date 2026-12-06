mod common;

use app::auth::access::{Campuses, Institutions, Scope};
use app::auth::seed::grant;
use app::http::list::{Dir, FilterKind, FilterSpec, ListQuery, ListSpec, escape_like};
use common::*;
use laravel::testing::prelude::*;
use serde_json::Value;

// Reglas 10 y 24: contrato de listas (ListQuery) sin inyección.

const SPEC: ListSpec = ListSpec {
    select: "SELECT u.id, u.name FROM users u",
    from: "FROM users u",
    sorts: &[("name", "lower(u.name)"), ("email", "lower(u.email)"), ("id", "u.id")],
    default_sort: "name",
    default_dir: Dir::Asc,
    tiebreak: "u.id",
    search_columns: &["u.name", "u.email"],
    filters: &[
        FilterSpec {
            name: "is_active",
            column: "u.is_active",
            kind: FilterKind::Bool,
        },
        FilterSpec {
            name: "campus_id",
            column: "u.campus_id",
            kind: FilterKind::Int,
        },
        FilterSpec {
            name: "name",
            column: "u.name",
            kind: FilterKind::Text,
        },
    ],
};

async fn run(query: &str, scope: Scope) -> (Vec<String>, Value) {
    let list = ListQuery::parse(query, &SPEC).unwrap_or_else(|e| panic!("{query}: {e:?}"));
    let mut binds = Vec::new();
    let sql = scope.sql("u.institution_id", "u.campus_id", &mut binds);
    let (rows, total) = list.run(&SPEC, sql, binds).await.unwrap();
    (
        rows.iter().map(|r| r.try_get::<String>("name").unwrap()).collect(),
        list.meta(total),
    )
}

fn all() -> Scope {
    Scope {
        institutions: Institutions::All,
        campuses: Campuses::All,
    }
}

async fn named(email: &str, name: &str, campus: Option<usize>) -> i64 {
    let id = bare(email, campus).await.unwrap();
    laravel::db::query!("UPDATE users SET name = {name} WHERE id = {id}")
        .update()
        .await
        .unwrap();
    id
}

#[laravel::test]
async fn parameters_are_validated_against_the_whitelists(_app: Application) -> laravel::Result<()> {
    // Valores por defecto.
    let list = ListQuery::parse("", &SPEC).unwrap();
    assert_eq!(
        (list.page, list.per_page, list.search.clone(), list.dir),
        (1, 5, None, Dir::Asc)
    );
    // per_page permitido: 5, 10, 25, 50.
    for per_page in [5, 10, 25, 50] {
        assert_eq!(
            ListQuery::parse(&format!("per_page={per_page}"), &SPEC)
                .unwrap()
                .per_page,
            per_page
        );
    }
    for bad in [
        "page=0",
        "page=-1",
        "page=abc",
        "page=",
        "per_page=0",
        "per_page=7",
        "per_page=100",
        "per_page=x",
        "sort=password",
        "sort=u.id",
        "sort=name;DROP",
        "dir=sideways",
        "filter[password]=x",
        "filter[is_active]=maybe",
        "filter[campus_id]=abc",
        "filter[name]=",
        "filter[]=x",
        "filter[is_active",
    ] {
        assert!(ListQuery::parse(bad, &SPEC).is_err(), "{bad} debía dar 422");
    }
    // search: trim, vacío = sin búsqueda, <= 100 caracteres.
    assert_eq!(
        ListQuery::parse("search=%20%20ana%20%20", &SPEC)
            .unwrap()
            .search
            .as_deref(),
        Some("ana")
    );
    assert_eq!(ListQuery::parse("search=%20%20", &SPEC).unwrap().search, None);
    assert!(ListQuery::parse(&format!("search={}", "a".repeat(100)), &SPEC).is_ok());
    assert!(ListQuery::parse(&format!("search={}", "a".repeat(101)), &SPEC).is_err());
    // El escape cubre %, _ y el propio carácter de escape.
    assert_eq!(escape_like(r"100%_a\b"), r"100\%\_a\\b");
    Ok(())
}

#[laravel::test]
async fn pagination_total_and_scope_apply_to_both_rows_and_total(_app: Application) -> laravel::Result<()> {
    let (institution, a, _) = app::auth::seed::demo_institution().await?;
    for index in 0..12 {
        named(
            &format!("a{index:02}@example.org"),
            &format!("Alumno {index:02}"),
            Some(0),
        )
        .await;
    }
    for index in 0..3 {
        named(&format!("b{index}@example.org"), &format!("Otro {index}"), Some(1)).await;
    }
    foreign_user("f@example.org", "reader").await?;

    // Alcance de un administrador del plantel A: 12 filas (ni el B ni la otra institución), total 12.
    let scope = Scope {
        institutions: Institutions::One(institution),
        campuses: Campuses::One(a),
    };
    let (names, meta) = run("", scope).await;
    assert_eq!(names.len(), 5);
    assert_eq!(meta["total"], 12);
    assert_eq!(meta["last_page"], 3);
    let (names, meta) = run("page=3", scope).await;
    assert_eq!(names, ["Alumno 10", "Alumno 11"]);
    assert_eq!((meta["page"].as_i64(), meta["per_page"].as_i64()), (Some(3), Some(5)));
    // Más allá de la última página: vacío, con el total correcto.
    let (names, meta) = run("page=9", scope).await;
    assert!(names.is_empty() && meta["total"] == 12);
    // per_page 10 y orden descendente por nombre.
    let (names, meta) = run("per_page=10&dir=desc", scope).await;
    assert_eq!(names[0], "Alumno 11");
    assert_eq!((names.len(), meta["last_page"].as_i64()), (10, Some(2)));
    // Alcance vacío: cero filas y total 0 (nunca "sin filtro").
    let (names, meta) = run("", Scope::EMPTY).await;
    assert!(names.is_empty() && meta["total"] == 0 && meta["last_page"] == 1);
    // Todo.
    let (_, meta) = run("per_page=50", all()).await;
    assert_eq!(meta["total"], 16);
    // Filtros tipados.
    let (_, meta) = run(&format!("filter[campus_id]={a}"), all()).await;
    assert_eq!(meta["total"], 12);
    laravel::db::query!("UPDATE users SET is_active = false WHERE email = 'a00@example.org'")
        .update()
        .await?;
    let (names, _) = run("filter[is_active]=false", all()).await;
    assert_eq!(names, ["Alumno 00"]);
    let (_, meta) = run("filter[is_active]=true", scope).await;
    assert_eq!(meta["total"], 11);
    let (names, _) = run("filter[name]=Otro%201", all()).await;
    assert_eq!(names, ["Otro 1"]);
    Ok(())
}

#[laravel::test]
async fn search_escapes_wildcards_and_never_interpolates(_app: Application) -> laravel::Result<()> {
    named("p1@example.org", "Descuento 100%", Some(0)).await;
    named("p2@example.org", "Descuento 1000", Some(0)).await;
    named("p3@example.org", "Guion_bajo", Some(0)).await;
    named("p4@example.org", "GuionXbajo", Some(0)).await;
    named("p5@example.org", r"Ruta\directa", Some(0)).await;
    named("p6@example.org", "Rutaadirecta", Some(0)).await;
    named("p7@example.org", "Ana López", Some(0)).await;

    // `%` y `_` son literales (si no, "100%" encontraría también "1000" y "_" a todos).
    let (names, meta) = run("search=100%25", all()).await;
    assert_eq!(names, ["Descuento 100%"]);
    assert_eq!(meta["total"], 1);
    let (names, _) = run("search=n_b", all()).await;
    assert_eq!(names, ["Guion_bajo"]);
    let (_, meta) = run("search=%25", all()).await;
    assert_eq!(meta["total"], 1); // solo el nombre con un % literal
    let (_, meta) = run("search=_", all()).await;
    assert_eq!(meta["total"], 1);
    // El propio carácter de escape también es literal.
    let (names, _) = run("search=Ruta%5Cdir", all()).await;
    assert_eq!(names, [r"Ruta\directa"]);
    // ILIKE: sin distinguir mayúsculas y por correo.
    let (names, _) = run("search=ANA%20L%C3%93P", all()).await;
    assert_eq!(names, ["Ana López"]);
    let (names, _) = run("search=p7@example", all()).await;
    assert_eq!(names, ["Ana López"]);
    // Inyección: se trata como texto; la tabla sigue ahí.
    for attack in [
        "'%3B%20DROP%20TABLE%20users%3B%20--",
        "%22%20OR%201%3D1%20--",
        "x')%20OR%20('1'%3D'1",
    ] {
        let (names, meta) = run(&format!("search={attack}"), all()).await;
        assert!(names.is_empty() && meta["total"] == 0, "{attack}");
    }
    let count = laravel::db::query!("SELECT count(*) FROM users")
        .scalar::<i64>()
        .await?
        .unwrap();
    assert_eq!(count, 7);
    // Filtro de texto con comillas: enlazado, no interpolado.
    let (names, _) = run("filter[name]=a'%20OR%20'1'%3D'1", all()).await;
    assert!(names.is_empty());
    Ok(())
}

#[laravel::test]
async fn sort_uses_fixed_fragments_and_pagination_is_stable(_app: Application) -> laravel::Result<()> {
    // Nombres repetidos: el desempate por id mantiene un orden estable entre páginas.
    for index in 0..8 {
        named(&format!("d{index}@example.org"), "Igual", Some(0)).await;
    }
    let (first, _) = run("per_page=5&sort=name", all()).await;
    let (second, _) = run("per_page=5&sort=name&page=2", all()).await;
    assert_eq!(first.len() + second.len(), 8);
    let ids = |query: &'static str| async move {
        let list = ListQuery::parse(query, &SPEC).unwrap();
        let (rows, _) = list.run(&SPEC, "TRUE".to_owned(), Vec::new()).await.unwrap();
        rows.iter().map(|r| r.try_get::<i64>("id").unwrap()).collect::<Vec<_>>()
    };
    let page_one = ids("per_page=5&sort=name").await;
    let page_two = ids("per_page=5&sort=name&page=2").await;
    let mut together = page_one.clone();
    together.extend(page_two);
    let mut sorted = together.clone();
    sorted.sort_unstable();
    assert_eq!(together, sorted, "sin repeticiones ni saltos entre páginas");
    // Orden por correo, por id y descendente.
    assert_eq!(ids("sort=id&dir=desc&per_page=5").await[0], *sorted.last().unwrap());
    grant(1, "dashboard", "reader").await.ok(); // sin efecto: solo asegura que el helper `grant` se importa
    Ok(())
}

#[laravel::test]
async fn selectors_are_positive_integers_and_failures_map_to_422_or_404(_app: Application) -> laravel::Result<()> {
    use app::auth::access::SelectorError;
    use app::http::list::{selector_error, selectors};
    assert_eq!(
        selectors("institution_id=3&campus_id=9&page=2").unwrap(),
        (Some(3), Some(9))
    );
    assert_eq!(selectors("").unwrap(), (None, None));
    for bad in [
        "institution_id=abc",
        "campus_id=0",
        "campus_id=-1",
        "institution_id=",
        "campus_id=1.5",
    ] {
        assert!(selectors(bad).is_err(), "{bad}");
    }
    assert_eq!(selector_error(SelectorError::Invalid).status().as_u16(), 422);
    assert_eq!(selector_error(SelectorError::OutOfScope).status().as_u16(), 404);
    Ok(())
}
