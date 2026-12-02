use serde::{Deserialize, Serialize};
use sqlx::FromRow;

// Row in the `users` table. Not sent to clients (contains the hash).
#[derive(FromRow)]
pub struct User {
    pub id: i64,
    #[allow(dead_code)] // selected for completeness; not used after lookup
    pub username: String,
    pub password_hash: String,
}

// Row in the `notes` table. Returned to clients as JSON.
#[derive(FromRow, Serialize)]
pub struct Note {
    pub id: i64,
    pub user_id: i64,
    pub title: String,
    pub body: String,
    pub created_at: String,
}

// Request body for /register and /login.
#[derive(Deserialize)]
pub struct AuthInput {
    pub username: String,
    pub password: String,
}

// Request body for creating/updating a note.
#[derive(Deserialize)]
pub struct NoteInput {
    pub title: String,
    pub body: String,
}

// What we send back after register/login.
#[derive(Serialize)]
pub struct TokenResponse {
    pub token: String,
}
