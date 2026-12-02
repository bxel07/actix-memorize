mod auth;
mod handlers;
mod models;

use actix_web::{web, App, HttpServer};
use sqlx::sqlite::SqlitePoolOptions;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // Open (and create if missing) the SQLite file app.db in the working dir.
    let pool = SqlitePoolOptions::new()
        .connect("sqlite:app.db?mode=rwc")
        .await
        .expect("failed to open database");

    // Create tables if they don't exist yet (simple built-in migration).
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS users (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            username      TEXT NOT NULL UNIQUE,
            password_hash TEXT NOT NULL
        )",
    )
    .execute(&pool)
    .await
    .expect("failed to create users table");

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS notes (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id    INTEGER NOT NULL,
            title      TEXT NOT NULL,
            body       TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (user_id) REFERENCES users(id)
        )",
    )
    .execute(&pool)
    .await
    .expect("failed to create notes table");

    println!("listening on http://127.0.0.1:8080");

    HttpServer::new(move || {
        App::new()
            // make the pool available to every handler via web::Data
            .app_data(web::Data::new(pool.clone()))
            // auth
            .route("/register", web::post().to(handlers::register))
            .route("/login", web::post().to(handlers::login))
            // notes CRUD
            .route("/notes", web::get().to(handlers::list_notes))
            .route("/notes", web::post().to(handlers::create_note))
            .route("/notes/{id}", web::get().to(handlers::get_note))
            .route("/notes/{id}", web::put().to(handlers::update_note))
            .route("/notes/{id}", web::delete().to(handlers::delete_note))
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}
