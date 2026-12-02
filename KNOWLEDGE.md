# Rust refresher — tied to this codebase

A cheat-sheet for the stuff that trips you up after a break: variables,
borrowing, `derive`, serde. Every point references real code in this repo so you
can look at it in context instead of reading theory.

---

## 1. Variables: everything is immutable by default

```rust
let hash = ...;        // immutable — you cannot reassign `hash`
let mut exp = ...;     // `mut` makes it reassignable
```

- `let x = 5;` → you **cannot** do `x = 6;` later. That's the default.
- Need to change it? `let mut x = 5;` then `x = 6;` is fine.
- This is the opposite of most languages. If the compiler says *"cannot assign
  twice to immutable variable"*, you forgot `mut`.

Shadowing is allowed and common — re-`let` the same name to transform a value:

```rust
// handlers.rs — login()
let user = sqlx::query_as::<_, User>(...).await;   // user: Result<Option<User>, _>
let user = match user {                            // user: User  (new binding, same name)
    Ok(Some(u)) => u,
    ...
};
```

That second `let user` is a *new* variable that happens to reuse the name. This
is idiomatic, not a mistake.

---

## 2. Ownership + the borrow checker (the big one)

**Rule of thumb:** every value has exactly one owner. When the owner goes out of
scope, the value is freed. You can either **move** a value (give ownership away)
or **borrow** it (`&`, lend a temporary reference).

### Borrowing with `&`

```rust
// handlers.rs — register()
.bind(&body.username)   // &  = "lend me a read-only reference, don't take ownership"
.bind(&hash)
```

Why `&`? Because `body` and `hash` are used again afterwards. If you passed them
*by value* (without `&`), they'd be **moved** into `.bind()` and you couldn't
touch them on the next line. `&` says "just borrow it, I still own it."

- `&x` → shared/immutable borrow. Many allowed at once. Read-only.
- `&mut x` → exclusive/mutable borrow. Only **one** at a time, and no shared
  borrows while it's alive. This is the rule that prevents data races.

The borrow checker's whole job: **references must never outlive the thing they
point to, and you can't have a `&mut` while other borrows exist.** When it
complains, it's almost always one of those two.

### Moves

```rust
let id = path.into_inner();   // handlers.rs — takes the i64 OUT of path (path is consumed)
```

`into_*` methods usually **consume** (move out of) the receiver. After this,
`path` is gone. That's fine here because we don't need it again.

### `.clone()` — the escape hatch

```rust
// main.rs
.app_data(web::Data::new(pool.clone()))
```

The closure runs once per worker thread, so each needs its own handle to the
pool. `pool.clone()` makes a cheap copy. For `SqlitePool` (and `web::Data`,
`Arc`, etc.) `clone()` doesn't copy the database — it bumps a reference count and
hands back another handle to the *same* pool. Cloning is how you say "I need my
own owned copy" when borrowing won't work.

### `.get_ref()`

```rust
// handlers.rs
.execute(pool.get_ref())
```

`pool` is a `web::Data<SqlitePool>` (a smart-pointer wrapper). `.get_ref()`
borrows the `&SqlitePool` inside it, which is what sqlx wants. Think of it as
"reach through the wrapper and lend me the real thing."

### String types you'll keep meeting

- `String` → owned, growable, heap-allocated. You own it.
- `&str` → a borrowed view into a string you don't own.
- `.strip_prefix("Bearer ")` (auth.rs) returns `Option<&str>` — a borrowed slice,
  no allocation.

If a function wants `&str` and you have a `String`, just pass `&my_string` — it
auto-converts.

---

## 3. `#[derive(...)]` — free trait implementations

A **trait** is like an interface. `#[derive(X)]` tells the compiler "write the
boilerplate implementation of trait `X` for this struct for me."

```rust
// models.rs
#[derive(FromRow, Serialize)]
pub struct Note {
    pub id: i64,
    pub title: String,
    ...
}
```

- `FromRow` (from sqlx) → auto-generates code to build a `Note` from a database
  row, matching column names to fields. Without it you'd write that mapping by
  hand.
- `Serialize` (from serde) → auto-generates code to turn a `Note` into JSON.
- `Deserialize` → the reverse: build the struct *from* incoming JSON.

Common ones you'll see / want:
`Debug` (print with `{:?}`), `Clone` (enable `.clone()`), `PartialEq` (`==`),
`Default`, plus the serde/sqlx ones above.

**Key point:** derive only works if *every field* also implements that trait.
`String` and `i64` already do `Serialize`, so `Note` can derive it for free.

---

## 4. serde — the JSON layer

serde = **ser**ialize/**de**serialize. Two directions:

| Direction        | Trait         | Where in this repo                          |
|------------------|---------------|---------------------------------------------|
| Struct → JSON    | `Serialize`   | `Note`, `TokenResponse` (sent to client)    |
| JSON → Struct    | `Deserialize` | `AuthInput`, `NoteInput` (request bodies)   |

### Incoming JSON → struct

```rust
// models.rs
#[derive(Deserialize)]
pub struct NoteInput {
    pub title: String,
    pub body: String,
}

// handlers.rs
pub async fn create_note(..., body: web::Json<NoteInput>) -> impl Responder {
```

`web::Json<NoteInput>` tells Actix: "read the request body, parse it as JSON into
a `NoteInput`." If the JSON is missing a field or has the wrong type, Actix
rejects it with a 400 before your code even runs. Field names in the struct must
match the JSON keys (`{"title": "...", "body": "..."}`).

### Struct → outgoing JSON

```rust
// handlers.rs
HttpResponse::Ok().json(TokenResponse { token: make_token(id) })
```

`.json(x)` calls serde's `Serialize` on `x` and sets the `Content-Type` header.
Output here: `{"token":"eyJ..."}`.

### serde attributes worth remembering

You don't use these in the repo yet, but they're the 20% you'll reach for:

```rust
#[derive(Serialize, Deserialize)]
struct Example {
    #[serde(rename = "userName")]      // JSON key differs from field name
    user_name: String,

    #[serde(default)]                  // use Default if missing from JSON
    count: i32,

    #[serde(skip_serializing_if = "Option::is_none")]  // omit null fields
    nickname: Option<String>,
}
```

- `serde` = the core traits. `serde_json` = the actual JSON format (Actix pulls
  it in for you here, which is why you don't see it in `Cargo.toml` directly).

---

## 5. `Option` and `Result` — no null, no exceptions

Rust has no `null` and no exceptions. Instead:

- `Option<T>` → `Some(value)` or `None`. "Maybe there's a value."
- `Result<T, E>` → `Ok(value)` or `Err(error)`. "This might fail."

You handle them with `match`:

```rust
// handlers.rs — one_note()
match note {
    Ok(Some(n)) => HttpResponse::Ok().json(n),      // found it
    Ok(None)    => HttpResponse::NotFound().body("note not found"),  // query ok, no row
    Err(_)      => HttpResponse::InternalServerError().body("db error"), // query failed
}
```

Note the **nested** match: the query returns `Result<Option<Note>, Error>` — it
can fail (`Err`), or succeed but find nothing (`Ok(None)`).

Shortcuts you'll see:

```rust
.unwrap_or(false)            // auth.rs: get the value, or this default if None/Err
.unwrap_or_else(|_| "...")   // same, but compute the default lazily
.expect("message")           // auth.rs/main.rs: unwrap, or crash with this message
```

- `.unwrap()` / `.expect()` → crash on `None`/`Err`. Only use where failure is a
  real bug (startup, signing a token you just built). **Never** on user input.
- The `?` operator (not in this repo, but everywhere else): `let x = thing()?;`
  means "unwrap, or return the `Err` from this function early." It's the clean
  alternative to deep `match` ladders.

---

## 6. async / await (just enough)

Every handler is `async fn`. Anything doing I/O (DB, network) returns a *future*
and you `.await` it:

```rust
let result = sqlx::query(...).execute(pool.get_ref()).await;
//                                                    ^^^^^ run it, yield until done
```

- `.await` doesn't block the thread — it lets the runtime (tokio, started by
  `#[actix_web::main]`) do other work meanwhile.
- You can only `.await` inside an `async fn`.
- `#[actix_web::main]` on `main()` is what boots the async runtime so `main` can
  be `async`.

---

## 7. The `AuthUser` extractor — how "middleware" works here

```rust
// auth.rs
impl FromRequest for AuthUser { ... }

// handlers.rs
pub async fn list_notes(pool: web::Data<SqlitePool>, user: AuthUser) -> impl Responder {
```

Actix builds each handler argument by calling its `FromRequest` impl. By
implementing `FromRequest` for `AuthUser`, just *naming it as a parameter* forces
token validation to run first. If the token is missing/invalid, `FromRequest`
returns an error and the handler body never executes. That's the whole auth
gate — no separate middleware registration.

This is the pattern to internalize: **in Actix, handler parameters are
requests for data, and each type knows how to extract itself.** `web::Json<T>`,
`web::Path<T>`, `web::Data<T>`, and your own `AuthUser` all work this way.

---

## 8. Quick "why won't it compile" table

| Compiler says…                                   | Usually means                                        |
|--------------------------------------------------|------------------------------------------------------|
| cannot assign twice to immutable variable        | add `mut` to the `let`                               |
| borrow of moved value / value used after move    | you passed by value; borrow with `&` or `.clone()`   |
| cannot borrow as mutable … also borrowed          | a `&mut` overlaps with another borrow; shrink a scope |
| trait bound `Serialize` is not satisfied          | add `#[derive(Serialize)]` (and to nested types)     |
| `?` couldn't convert the error                    | error types differ; map it or change the return type |
| missing lifetime specifier                        | a returned reference needs a `'a` tying it to input  |

---

## 9. What to re-memorize first (priority order)

1. **`mut`, `&`, `&mut`, move vs borrow** — 80% of early fights are here.
2. **`match` on `Option`/`Result`** — this is your error handling and null-safety.
3. **`#[derive(...)]`** — know that it's auto-generated trait code, and the
   serde/sqlx ones are what wire your structs to JSON and the DB.
4. **`.clone()` / `web::Data` / `Arc`** — cheap shared ownership when borrowing
   won't reach across a closure or thread.
5. Everything else you can look up as you go.
