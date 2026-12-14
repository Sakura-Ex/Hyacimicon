//! 货币战争小队词缀。
use crate::model::{Effect, Scenario, TalentTemplate, Target};
use std::sync::OnceLock;

impl Scenario {
    /// 辅助机械臂单元对主目标施加拘束。
    pub fn register_restraint(&mut self) -> Result<Effect, String> {
        self.register_status(
            include_str!("../../../rules/restraint.status"),
            Target::AbilityTarget,
        )
    }
    /// 返回敌方「玄气噬身」全体命中时的噬命效果。由敌方动作决定施放时机。
    pub fn register_life_drain(&mut self) -> Result<Effect, String> {
        self.register_status(
            include_str!("../../../rules/life_drain.status"),
            Target::AllEnemies,
        )
    }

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
