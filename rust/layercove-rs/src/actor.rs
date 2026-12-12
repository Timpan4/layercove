//! Request identity, resolved from the shared database on every authenticated request.
use crate::{ApiError, ApiResult};
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct Actor {
    pub user_id: Option<i64>,
    pub username: Option<String>,
    pub api_key_id: Option<i64>,
    pub printer_ids: Option<Vec<i64>>,
    pub is_admin: bool,
    pub auth_enabled: bool,
    pub permissions: HashSet<String>,
}

impl Actor {
    pub fn has(&self, permission: &str) -> bool {
        self.unrestricted() || self.permissions.contains(permission)
    }
    fn unrestricted(&self) -> bool {
        self.is_admin || (!self.auth_enabled && self.api_key_id.is_none())
    }
    pub fn require(&self, permission: &str) -> ApiResult<()> {
        authorize(self.has(permission))
    }
    pub fn admin(&self) -> ApiResult<()> {
        authorize(self.unrestricted())
    }
    pub fn owns(&self, owner: Option<i64>) -> bool {
        self.unrestricted() || (owner.is_some() && self.user_id == owner)
    }
    pub fn can_access(&self, action: &str, owner: Option<i64>) -> bool {
        self.has(&format!("{action}_all"))
            || (action.ends_with(":read") && self.has(action))
            || (self.owns(owner) && self.has(&format!("{action}_own")))
    }
    pub fn access(&self, action: &str, owner: Option<i64>) -> ApiResult<()> {
        authorize(self.can_access(action, owner))
    }
    pub fn printer(&self, id: i64) -> ApiResult<()> {
        authorize(
            self.printer_ids
                .as_ref()
                .is_none_or(|ids| ids.contains(&id)),
        )
    }
}

fn authorize(granted: bool) -> ApiResult<()> {
    if granted {
        Ok(())
    } else {
        Err(ApiError::forbidden("Insufficient permissions"))
    }
}
