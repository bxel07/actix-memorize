use actix_web::{dev::Payload, error::ErrorUnauthorized, Error, FromRequest, HttpRequest};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use std::future::{ready, Ready};
use std::time::{SystemTime, UNIX_EPOCH};

// The signing secret. In real use set JWT_SECRET; otherwise a dev default is used.
fn secret() -> String {
    std::env::var("JWT_SECRET").unwrap_or_else(|_| "dev-secret-change-me".to_string())
}

// What we store inside the token.
#[derive(Serialize, Deserialize)]
pub struct Claims {
    pub sub: i64,   // user id
    pub exp: usize, // expiry, unix seconds
}

// Build a signed token for a user, valid for 24h.
pub fn make_token(user_id: i64) -> String {
    let exp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as usize
        + 60 * 60 * 24;

    let claims = Claims { sub: user_id, exp };
    let key = EncodingKey::from_secret(secret().as_bytes()).expect("bad encoding key");
    encode(&Header::default(), &claims, &key).expect("failed to sign token")
}

// Add `user: AuthUser` as a handler argument to require a valid token.
// The user id is pulled out of the verified token.
pub struct AuthUser {
    pub id: i64,
}

impl FromRequest for AuthUser {
    type Error = Error;
    type Future = Ready<Result<Self, Error>>;

    fn from_request(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        let token = req
            .headers()
            .get("Authorization")
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.strip_prefix("Bearer "));

        let token = match token {
            Some(t) => t,
            None => return ready(Err(ErrorUnauthorized("missing bearer token"))),
        };

        let key = match DecodingKey::from_secret(secret().as_bytes()) {
            Ok(k) => k,
            Err(_) => return ready(Err(ErrorUnauthorized("server key error"))),
        };

        let decoded = decode::<Claims>(token, &key, &Validation::default());

        match decoded {
            Ok(data) => ready(Ok(AuthUser { id: data.claims.sub })),
            Err(_) => ready(Err(ErrorUnauthorized("invalid or expired token"))),
        }
    }
}
