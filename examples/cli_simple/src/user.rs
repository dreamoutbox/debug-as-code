/// User passed into verification functions during debugger spikes.
#[derive(Debug, Clone)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub roles: Vec<String>,
}

impl User {
    pub fn new(id: u64, name: &str, roles: &[&str]) -> Self {
        Self {
            id,
            name: name.to_string(),
            roles: roles.iter().map(|role| (*role).to_string()).collect(),
        }
    }
}
