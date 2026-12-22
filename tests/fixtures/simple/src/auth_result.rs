/// Struct returned from `verify_user` to test struct return-value inspection.
#[derive(Debug, Clone)]
pub struct AuthResult {
    pub allowed: bool,
    pub reason: String,
    pub score: i32,
}

impl AuthResult {
    pub fn new(allowed: bool, reason: String, score: i32) -> Self {
        Self {
            allowed,
            reason,
            score,
        }
    }
}
