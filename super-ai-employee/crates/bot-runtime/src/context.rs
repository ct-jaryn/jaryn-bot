use anyhow::Result;
use bot_desktop::{default_driver, mock::MockDesktopDriver, DesktopDriver};
use bot_policy::{GrantedApproval, OpenTakeoverSummary, PolicyRule, PolicyStore};
use bot_store::{repo, Store};
use std::path::Path;

/// Bot 2.0 运行时上下文容器：集中持有持久化仓储与桌面驱动。
pub struct Runtime {
    pub store: Store,
    pub driver: Box<dyn DesktopDriver>,
}

impl Runtime {
    pub fn open(root: &Path) -> Result<Self> {
        let store = Store::init(root)?;
        let driver = default_driver(root);
        sync_driver_human_lock(&store, driver.as_ref());
        Ok(Self { store, driver })
    }

    /// 构造强制使用仿真桌面驱动的运行时（专供跨平台自动化测试，避免在 Windows 触碰真实桌面）。
    pub fn open_mock(root: &Path) -> Result<Self> {
        let store = Store::init(root)?;
        let driver = Box::new(MockDesktopDriver::new(root));
        sync_driver_human_lock(&store, driver.as_ref());
        Ok(Self { store, driver })
    }

    pub fn with_driver(store: Store, driver: Box<dyn DesktopDriver>) -> Self {
        sync_driver_human_lock(&store, driver.as_ref());
        Self { store, driver }
    }
}

fn sync_driver_human_lock(store: &Store, driver: &dyn DesktopDriver) {
    if let Ok(conn) = store.open() {
        if let Ok(Some(_)) = repo::takeovers::find_any_open(&conn) {
            driver.set_human_lock(true);
        }
    }
}

/// 将 `bot-store` 适配为 `bot-policy::PolicyStore` 端口，维持 L1 间零耦合。
pub struct StorePolicyAdapter<'a> {
    store: &'a Store,
}

impl<'a> StorePolicyAdapter<'a> {
    pub fn new(store: &'a Store) -> Self {
        Self { store }
    }
}

impl PolicyStore for StorePolicyAdapter<'_> {
    fn open_takeover(&self) -> Result<Option<OpenTakeoverSummary>> {
        let conn = self.store.open()?;
        Ok(repo::takeovers::find_any_open(&conn)?.map(|v| OpenTakeoverSummary {
            id: v["id"].as_str().unwrap_or("").to_string(),
            reason_kind: v["reason_kind"].as_str().unwrap_or("human_lock").to_string(),
            summary: v["summary"].as_str().unwrap_or("").to_string(),
        }))
    }

    fn list_rules(&self) -> Result<Vec<PolicyRule>> {
        let conn = self.store.open()?;
        Ok(repo::policy_rules::list_all(&conn)?
            .into_iter()
            .map(|r| PolicyRule {
                id: r.id,
                effect: r.effect,
                tool_pattern: r.tool_pattern,
                target_prefix: r.target_prefix,
                risk_tier: r.risk_tier,
                note: r.note,
            })
            .collect())
    }

    fn consume_matching_approval(
        &self,
        task_id: Option<&str>,
        tool: &str,
        target: &str,
    ) -> Result<Option<GrantedApproval>> {
        let conn = self.store.open()?;
        let found = repo::approvals::consume_matching_grant(
            &conn,
            task_id.unwrap_or(""),
            tool,
            target,
        )?;
        Ok(found.map(|(id, scope)| GrantedApproval { id, scope }))
    }
}
