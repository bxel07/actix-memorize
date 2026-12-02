# Practice — extend this backend

Hands-on reps against the real code. Do them in order; each one leans on the one
before. Write the code yourself first — solutions are folded at the bottom of
each exercise, open them only to check.

Keep the server running in one terminal (`cargo run`) and poke it with `curl` in
another. Grab a token first:

```bash
TOKEN=$(curl -s -X POST localhost:8080/register \
  -H 'Content-Type: application/json' \
  -d '{"username":"practice","password":"pw"}' | sed 's/.*"token":"//;s/".*//')
```

---

## 1. Add a field to notes  ·  *serde + FromRow + SQL*

Give notes a `done` boolean (default `false`). It should persist and show up in
JSON.

**Done when:** `GET /notes` returns `"done":false` on new notes.

**Hints:** touch `notes` table DDL in `main.rs`, the `Note` struct in `models.rs`,
and every `SELECT` column list. SQLite has no bool — use `INTEGER` and map to
Rust `bool` (sqlx does this for you).

<details><summary>solution</summary>

- `main.rs`, in the `CREATE TABLE notes`: add `done INTEGER NOT NULL DEFAULT 0,`
- `models.rs`, in `Note`: add `pub done: bool,`
- Every `SELECT id, user_id, title, body, created_at ...` → add `, done`.
  (There are three: `list_notes`, `one_note`, and… that's it — `one_note` is
  reused by create/get/update.)

No change to `INSERT` needed; the column defaults to 0.
</details>

---

## 2. A `GET /me` endpoint  ·  *the extractor + Option/Result*

Return the logged-in user's `id` and `username` as JSON.

**Done when:** `curl localhost:8080/me -H "Authorization: Bearer $TOKEN"` →
`{"id":1,"username":"practice"}`.

**Hints:** you already have `AuthUser { id }`. Query the `users` table for the
username. Make a small `#[derive(Serialize)]` response struct (don't reuse
`User` — it holds the password hash).

<details><summary>solution</summary>

`models.rs`:
```rust
#[derive(Serialize)]
pub struct Me {
    pub id: i64,
    pub username: String,
}
```

`handlers.rs`:
```rust
pub async fn me(pool: web::Data<SqlitePool>, user: AuthUser) -> impl Responder {
    let row = sqlx::query_as::<_, (i64, String)>(
        "SELECT id, username FROM users WHERE id = ?",
    )
    .bind(user.id)
    .fetch_optional(pool.get_ref())
    .await;

    match row {
        Ok(Some((id, username))) => HttpResponse::Ok().json(Me { id, username }),
        Ok(None) => HttpResponse::NotFound().body("user gone"),
        Err(_) => HttpResponse::InternalServerError().body("db error"),
    }
}
```
(Note: `query_as` into a tuple `(i64, String)` — handy when you don't want a
struct.)

`main.rs`: `.route("/me", web::get().to(handlers::me))`
</details>

---

## 3. Validate input  ·  *borrowing + early return*

Reject note creation when `title` is empty or longer than 100 chars, with a 400.

**Done when:** `POST /notes` with `{"title":"","body":"x"}` → `400`.

**Hints:** check `body.title` at the top of `create_note` before the SQL. Use
`.trim().is_empty()` and `.len()`. You're only *reading* `body.title`, so borrow
it — no `.clone()` needed.

<details><summary>solution</summary>

At the top of `create_note` (and `update_note` if you like):
```rust
let title = body.title.trim();
if title.is_empty() || title.len() > 100 {
    return HttpResponse::BadRequest().body("title must be 1–100 chars");
}
```
Note `title` here is a `&str` borrowed from `body` — fine, you still pass
`&body.title` to `.bind()` afterward.
</details>

---

## 4. A `PATCH /notes/{id}` partial update  ·  *Option fields in serde*

Let the client update *only* the title, *only* the body, or both. Missing fields
should be left unchanged.

**Done when:** `PATCH /notes/1` with `{"body":"only body"}` changes the body and
leaves the title alone.

**Hints:** new input struct with `Option<String>` fields. `#[serde(default)]` so
missing keys deserialize to `None`. Then only overwrite the columns that are
`Some`. Easiest path: read the current note, apply whichever fields are present,
write it back.

<details><summary>solution</summary>

`models.rs`:
```rust
#[derive(Deserialize)]
pub struct NotePatch {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
}
```

`handlers.rs` — read-modify-write keeps the SQL simple:
```rust
pub async fn patch_note(
    pool: web::Data<SqlitePool>,
    user: AuthUser,
    path: web::Path<i64>,
    body: web::Json<NotePatch>,
) -> impl Responder {
    let id = path.into_inner();

    // fetch current
    let current = sqlx::query_as::<_, Note>(
        "SELECT id, user_id, title, body, created_at FROM notes WHERE id = ? AND user_id = ?",
    )
    .bind(id).bind(user.id)
    .fetch_optional(pool.get_ref())
    .await;

    let current = match current {
        Ok(Some(n)) => n,
        Ok(None) => return HttpResponse::NotFound().body("note not found"),
        Err(_) => return HttpResponse::InternalServerError().body("db error"),
    };

    // apply whichever fields were sent
    let new_title = body.title.clone().unwrap_or(current.title);
    let new_body  = body.body.clone().unwrap_or(current.body);

    let r = sqlx::query("UPDATE notes SET title = ?, body = ? WHERE id = ? AND user_id = ?")
        .bind(&new_title).bind(&new_body).bind(id).bind(user.id)
        .execute(pool.get_ref())
        .await;

    match r {
        Ok(_) => one_note(&pool, user.id, id).await,
        Err(_) => HttpResponse::InternalServerError().body("db error"),
    }
}
```
`main.rs`: `.route("/notes/{id}", web::patch().to(handlers::patch_note))`

(The `.clone()` on `body.title` is because we need owned `String`s to hold while
borrowing `current`; try removing it and read the compiler error — good
borrow-checker rep.)
</details>

---

## 5. Collapse repetition with `?`  ·  *the `?` operator*

The `match result { Err(_) => 500, ... }` ladder repeats everywhere. Write one
handler using `?` instead, returning `Result<HttpResponse, actix_web::Error>`.

**Done when:** a handler compiles with `?` on the sqlx calls and still returns the
right responses.

**Hints:** change the return type to `Result<HttpResponse, actix_web::Error>`.
Map sqlx errors with `.map_err(actix_web::error::ErrorInternalServerError)?`.
Return `Ok(HttpResponse::...)` at the end.

<details><summary>solution</summary>

```rust
use actix_web::error::ErrorInternalServerError;

pub async fn list_notes(
    pool: web::Data<SqlitePool>,
    user: AuthUser,
) -> Result<HttpResponse, actix_web::Error> {
    let notes = sqlx::query_as::<_, Note>(
        "SELECT id, user_id, title, body, created_at FROM notes WHERE user_id = ? ORDER BY id DESC",
    )
    .bind(user.id)
    .fetch_all(pool.get_ref())
    .await
    .map_err(ErrorInternalServerError)?;   // <- early-returns a 500 on Err

    Ok(HttpResponse::Ok().json(notes))
}
```
`?` unwraps the `Ok`, or returns the `Err` (already converted to an actix error)
from the function. This is the real-world way to kill `match` ladders.
</details>

---

## 6. Write a test  ·  *`#[test]`, modules*

Add a unit test proving `make_token` then decoding round-trips the user id.

**Done when:** `cargo test` passes.

**Hints:** a `#[cfg(test)] mod tests` block in `auth.rs`. You'll need to expose a
decode path or test via the `Claims`. Keep it simple — call `make_token(42)`,
decode it with the same secret, assert `sub == 42`.

<details><summary>solution</summary>

In `auth.rs`, add at the bottom:
```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_roundtrips_user_id() {
        let token = make_token(42);
        let key = DecodingKey::from_secret(secret().as_bytes()).unwrap();
        let data = decode::<Claims>(&token, &key, &Validation::default()).unwrap();
        assert_eq!(data.claims.sub, 42);
    }
}
```
`#[cfg(test)]` means "only compile this when running tests." `use super::*;`
pulls in the parent module's items. Run with `cargo test`.
</details>

---

## Stretch goals (no solutions — you're ready)

- Add `GET /notes?q=word` that filters by title (SQL `LIKE`, `web::Query<T>`).
- Make token expiry configurable via an env var.
- Return structured JSON errors (`{"error": "..."}`) instead of plain text —
  make a helper and use it everywhere.
- Add a `tags` table (many-to-many) and `GET /notes/{id}/tags`.

When one of these fights you, the error message plus section 8 of `KNOWLEDGE.md`
is usually enough to unstick it.
