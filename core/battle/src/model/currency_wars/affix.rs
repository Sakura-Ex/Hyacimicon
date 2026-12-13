//! 货币战争小队词缀。
use crate::model::{Scenario, TalentTemplate};
use std::sync::OnceLock;

impl Scenario {
    /// 为当前全体队员安装永久创伤。组队完成后调用一次。
    pub fn add_permanent_wound(&mut self) -> Result<(), String> {
        static CACHE: OnceLock<Result<TalentTemplate, String>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                TalentTemplate::compile(include_str!("../../../rules/permanent-wound.talent"), 1)
            })
            .as_ref()
            .map_err(Clone::clone)?
            .install_team(self)
    }
}
