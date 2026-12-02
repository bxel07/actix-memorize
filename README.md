# actix-memorize

A tiny Actix-web backend: user auth with JWT + CRUD on "notes", stored in SQLite.
Kept deliberately small — a good refresher if you haven't touched Rust/Actix in a while.

## Stack

- **actix-web 4** — HTTP server
- **sqlx (SQLite)** — async DB access, runtime queries (no compile-time DB needed)
- **jsonwebtoken** — signs/verifies JWTs (HS256)
- **bcrypt** — password hashing

## Layout

```
src/
  main.rs      server setup, creates tables, wires routes
  models.rs    structs (DB rows + request/response bodies)
  auth.rs      JWT create/verify + the AuthUser extractor
  handlers.rs  the actual endpoints
```

The whole thing is ~4 small files. No migrations tool, no middleware, no traits to
implement — auth is a `FromRequest` extractor, so a handler just asks for
`user: AuthUser` to require a valid token.

## Run

```bash
cargo run
```

Listens on `http://127.0.0.1:8080` and creates `app.db` on first start.

Set a real secret in production (defaults to a dev value otherwise):

```bash
JWT_SECRET=something-long-and-random cargo run
```

## Endpoints

| Method | Path          | Auth | Body                      |
|--------|---------------|------|---------------------------|
| POST   | `/register`   | no   | `{username, password}`    |
| POST   | `/login`      | no   | `{username, password}`    |
| GET    | `/notes`      | yes  | –                         |
| POST   | `/notes`      | yes  | `{title, body}`           |
| GET    | `/notes/{id}` | yes  | –                         |
| PUT    | `/notes/{id}` | yes  | `{title, body}`           |
| DELETE | `/notes/{id}` | yes  | –                         |

`/register` and `/login` both return `{"token": "..."}`. Send it on protected
routes as `Authorization: Bearer <token>`. Notes are scoped to the logged-in user.

## Quick try

```bash
# register (or login) -> grab the token
TOKEN=$(curl -s -X POST localhost:8080/register \
  -H 'Content-Type: application/json' \
  -d '{"username":"alice","password":"pw123"}' | sed 's/.*"token":"//;s/".*//')

# create a note
curl -X POST localhost:8080/notes \
  -H "Authorization: Bearer $TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"title":"first","body":"hello"}'

# list your notes
curl localhost:8080/notes -H "Authorization: Bearer $TOKEN"
```

## Notes / things you might change later

- Passwords are bcrypt-hashed; tokens expire after 24h (see `auth.rs`).
- Errors are returned as plain-text bodies with sensible status codes
  (409 on duplicate username, 401 on bad auth, 404 on missing note).
- For anything bigger: move SQL into a `db.rs`, add real migrations (`sqlx migrate`),
  and return structured JSON errors.
