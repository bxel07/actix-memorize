use actix_web::{web, HttpResponse, Responder};
use sqlx::SqlitePool;

use crate::auth::{make_token, AuthUser};
use crate::models::{AuthInput, Note, NoteInput, TokenResponse, User};

// ---------- auth ----------

// POST /register  -> create a user, return a token
pub async fn register(pool: web::Data<SqlitePool>, body: web::Json<AuthInput>) -> impl Responder {
    let hash = match bcrypt::hash(&body.password, bcrypt::DEFAULT_COST) {
        Ok(h) => h,
        Err(_) => return HttpResponse::InternalServerError().body("hash error"),
    };

    let result = sqlx::query("INSERT INTO users (username, password_hash) VALUES (?, ?)")
        .bind(&body.username)
        .bind(&hash)
        .execute(pool.get_ref())
        .await;

    match result {
        Ok(r) => HttpResponse::Ok().json(TokenResponse {
            token: make_token(r.last_insert_rowid()),
        }),
        // UNIQUE constraint fails -> username already exists
        Err(_) => HttpResponse::Conflict().body("username already taken"),
    }
}

// POST /login  -> check password, return a token
pub async fn login(pool: web::Data<SqlitePool>, body: web::Json<AuthInput>) -> impl Responder {
    let user = sqlx::query_as::<_, User>(
        "SELECT id, username, password_hash FROM users WHERE username = ?",
    )
    .bind(&body.username)
    .fetch_optional(pool.get_ref())
    .await;

    let user = match user {
        Ok(Some(u)) => u,
        Ok(None) => return HttpResponse::Unauthorized().body("invalid credentials"),
        Err(_) => return HttpResponse::InternalServerError().body("db error"),
    };

    if bcrypt::verify(&body.password, &user.password_hash).unwrap_or(false) {
        HttpResponse::Ok().json(TokenResponse {
            token: make_token(user.id),
        })
    } else {
        HttpResponse::Unauthorized().body("invalid credentials")
    }
}

// ---------- notes CRUD (require auth, scoped to the logged-in user) ----------

// GET /notes
pub async fn list_notes(pool: web::Data<SqlitePool>, user: AuthUser) -> impl Responder {
    let notes = sqlx::query_as::<_, Note>(
        "SELECT id, user_id, title, body, created_at FROM notes WHERE user_id = ? ORDER BY id DESC",
    )
    .bind(user.id)
    .fetch_all(pool.get_ref())
    .await;

    match notes {
        Ok(n) => HttpResponse::Ok().json(n),
        Err(_) => HttpResponse::InternalServerError().body("db error"),
    }
}

// GET /notes/{id}
pub async fn get_note(
    pool: web::Data<SqlitePool>,
    user: AuthUser,
    path: web::Path<i64>,
) -> impl Responder {
    one_note(&pool, user.id, path.into_inner()).await
}

// POST /notes
pub async fn create_note(
    pool: web::Data<SqlitePool>,
    user: AuthUser,
    body: web::Json<NoteInput>,
) -> impl Responder {
    let result = sqlx::query("INSERT INTO notes (user_id, title, body) VALUES (?, ?, ?)")
        .bind(user.id)
        .bind(&body.title)
        .bind(&body.body)
        .execute(pool.get_ref())
        .await;

    match result {
        Ok(r) => one_note(&pool, user.id, r.last_insert_rowid()).await,
        Err(_) => HttpResponse::InternalServerError().body("db error"),
    }
}

// PUT /notes/{id}
pub async fn update_note(
    pool: web::Data<SqlitePool>,
    user: AuthUser,
    path: web::Path<i64>,
    body: web::Json<NoteInput>,
) -> impl Responder {
    let id = path.into_inner();
    let result = sqlx::query("UPDATE notes SET title = ?, body = ? WHERE id = ? AND user_id = ?")
        .bind(&body.title)
        .bind(&body.body)
        .bind(id)
        .bind(user.id)
        .execute(pool.get_ref())
        .await;

    match result {
        Ok(r) if r.rows_affected() == 0 => HttpResponse::NotFound().body("note not found"),
        Ok(_) => one_note(&pool, user.id, id).await,
        Err(_) => HttpResponse::InternalServerError().body("db error"),
    }
}

// DELETE /notes/{id}
pub async fn delete_note(
    pool: web::Data<SqlitePool>,
    user: AuthUser,
    path: web::Path<i64>,
) -> impl Responder {
    let id = path.into_inner();
    let result = sqlx::query("DELETE FROM notes WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user.id)
        .execute(pool.get_ref())
        .await;

    match result {
        Ok(r) if r.rows_affected() == 0 => HttpResponse::NotFound().body("note not found"),
        Ok(_) => HttpResponse::NoContent().finish(),
        Err(_) => HttpResponse::InternalServerError().body("db error"),
    }
}

// Helper: fetch a single note that belongs to the user and return it as JSON.
async fn one_note(pool: &SqlitePool, user_id: i64, id: i64) -> HttpResponse {
    let note = sqlx::query_as::<_, Note>(
        "SELECT id, user_id, title, body, created_at FROM notes WHERE id = ? AND user_id = ?",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(pool)
    .await;

    match note {
        Ok(Some(n)) => HttpResponse::Ok().json(n),
        Ok(None) => HttpResponse::NotFound().body("note not found"),
        Err(_) => HttpResponse::InternalServerError().body("db error"),
    }
}
