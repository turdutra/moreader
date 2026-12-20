//! Creating the first admin from the environment at startup (the alternative to `POST /setup`).

use db::{Db, UserRole, users};

use crate::{auth, password};

/// What [`bootstrap_admin`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bootstrap {
    /// An admin was created.
    Created,
    /// Users already exist, so nothing was done (the variables are ignored from then on).
    UsersExist,
    /// No credentials were given.
    NotConfigured,
}

#[derive(Debug)]
pub enum BootstrapError {
    /// Only one of the two variables is set, or the username/password is not acceptable.
    Invalid(String),
    Db(db::Error),
}

impl std::fmt::Display for BootstrapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(m) => write!(f, "{m}"),
            Self::Db(e) => write!(f, "database error: {e}"),
        }
    }
}

impl std::error::Error for BootstrapError {}

impl From<db::Error> for BootstrapError {
    fn from(e: db::Error) -> Self {
        Self::Db(e)
    }
}

/// Create an admin from `MOREADER_ADMIN_USER` / `MOREADER_ADMIN_PASSWORD` (passed in as `user`
/// and `pass`) if, and only if, there are no users yet. Safe to call on every start.
pub async fn bootstrap_admin(
    db: &Db,
    user: Option<&str>,
    pass: Option<&str>,
) -> Result<Bootstrap, BootstrapError> {
    let (user, pass) = match (user, pass) {
        (None, None) => return Ok(Bootstrap::NotConfigured),
        (Some(u), Some(p)) => (u, p),
        _ => {
            return Err(BootstrapError::Invalid(
                "set both MOREADER_ADMIN_USER and MOREADER_ADMIN_PASSWORD, or neither".into(),
            ));
        }
    };
    if users::count(db).await? > 0 {
        return Ok(Bootstrap::UsersExist);
    }
    let username = auth::validate_username(user)
        .map_err(|e| BootstrapError::Invalid(format!("MOREADER_ADMIN_USER: {}", e.message())))?;
    password::check_new_password(pass).map_err(|e| {
        BootstrapError::Invalid(format!("MOREADER_ADMIN_PASSWORD: {}", e.message()))
    })?;
    // Startup, nobody else is hashing: one slot and a generous wait.
    let hash = password::HashPool::new(1, std::time::Duration::from_secs(60))
        .hash(pass.to_owned())
        .await
        .map_err(|e| BootstrapError::Invalid(e.message().to_owned()))?;
    let created = users::create_if_empty(db, &username, &hash, UserRole::Admin).await?;
    Ok(if created.is_some() {
        Bootstrap::Created
    } else {
        Bootstrap::UsersExist
    })
}
