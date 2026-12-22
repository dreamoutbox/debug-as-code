mod auth_result;
mod user;

use auth_result::AuthResult;
use user::User;

#[inline(never)]
fn compute_score(base: i32, role_count: usize) -> i32 {
    let bonus = (role_count as i32) * 10;
    let total = base + bonus;
    std::hint::black_box(total)
}

#[inline(never)]
fn verify_user(user: &User, token: String, level: i32) -> AuthResult {
    let greeting = format!("hello {}", user.name);
    let tags = vec![
        String::from("debug"),
        String::from("spike"),
        user.name.clone(),
    ];
    let note: Option<String> = if level > 0 {
        Some(format!("level-{level}"))
    } else {
        None
    };
    let score = compute_score(level * 5, user.roles.len());
    let allowed = token == "secret-token" && user.id > 0 && score >= 20;
    let reason = match note {
        Some(label) => format!("{greeting} ({label}, tags={})", tags.len()),
        None => format!("{greeting} (no-level, tags={})", tags.len()),
    };
    let result = AuthResult::new(allowed, reason, score);
    std::hint::black_box(result)
}

fn main() {
    let user = User::new(42, "alice", &["admin", "dev"]);
    let token = String::from("secret-token");
    let result = verify_user(&user, token, 3);
    println!(
        "allowed={} score={} reason={}",
        result.allowed, result.score, result.reason
    );
}
