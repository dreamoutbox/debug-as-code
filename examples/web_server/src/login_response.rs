use serde::Serialize;

/// JSON payload returned by `POST /login`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LoginResponse {
    pub ok: bool,
    pub token: Option<String>,
}

impl LoginResponse {
    pub fn success(token: &str) -> Self {
        Self {
            ok: true,
            token: Some(token.to_owned()),
        }
    }

    pub fn unauthorized() -> Self {
        Self {
            ok: false,
            token: None,
        }
    }
}
