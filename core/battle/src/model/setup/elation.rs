//! 为当前参战实例登记欢愉技和角色专属规则。
//!
//! 所有欢愉角色均可通过 [`CharacterSetup::register_elation_skill`] 登记技能参数，
//! 通过 [`CharacterSetup::register_performer`] 向队伍已配置的阿哈时刻登记参演动作。
//! 砂金·戏浪、爻光和银狼 LV.999 各有一个专属登记入口，每种角色在一场战斗中限一名持有者。
use super::*;

impl CharacterSetup<'_> {
    /// 按当前实例 ID 写入欢愉技参数。
    ///
    /// 首次登记返回 `true`。重复登记会替换原参数并返回 `false`，调用方据此报告装配冲突。
    pub(crate) fn register_elation_skill(&mut self, rules: ElationSkillRules) -> bool {
        self.mechanics
            .elation_skills
            .insert(self.allies[self.index].id.clone(), rules)
            .is_none()
    }

    /// 装配前检查场景中是否已安装砂金·戏浪，已安装时返回错误。
    #[expect(deprecated, reason = "砂金·戏浪装队前检查既有绑定")]
    pub(crate) fn check_aventurine_sp(&self) -> Result<(), String> {
        if self.mechanics.aventurine_sp.is_some() {
            return Err("duplicate Aventurine SP in lineup".into());
        }
        Ok(())
    }

    /// 将砂金·戏浪的专属规则绑定到当前实例 ID，重复登记时保留原持有者并返回错误。
    #[expect(deprecated, reason = "砂金·戏浪登记旧角色配置")]
    pub(crate) fn register_aventurine_sp(&mut self, kit: AventurineSp) -> Result<(), String> {
        self.check_aventurine_sp()?;
        self.mechanics.aventurine_sp = Some((self.allies[self.index].id.clone(), kit));
        Ok(())
    }

    /// 装配前检查场景中是否已安装爻光，已安装时返回错误。
    #[expect(deprecated, reason = "爻光装队前检查既有绑定")]
    pub(crate) fn check_yao_guang(&self) -> Result<(), String> {
        if self.mechanics.yao_guang.is_some() {
            return Err("duplicate Yao Guang in lineup".into());
        }
        Ok(())
    }

    /// 用当前实例 ID 设置爻光的规则持有者，重复登记时保留原持有者并返回错误。
    #[expect(deprecated, reason = "爻光登记旧角色配置")]
    pub(crate) fn register_yao_guang(&mut self, mut kit: YaoGuang) -> Result<(), String> {
        self.check_yao_guang()?;
        kit.owner.clone_from(&self.allies[self.index].id);
        self.mechanics.yao_guang = Some(kit);
        Ok(())
    }

    /// 装配前检查场景中是否已安装银狼 LV.999，已安装时返回错误。
    #[expect(deprecated, reason = "银狼装队前检查既有绑定")]
    pub(crate) fn check_silver_wolf_999(&self) -> Result<(), String> {
        if self.mechanics.silver_wolf_999.is_some() {
            return Err("duplicate Silver Wolf LV.999 in lineup".into());
        }
        Ok(())
    }

    /// 按队员下标绑定银狼的欢愉规则，持有者的额外回合不可打断。
    #[expect(deprecated, reason = "银狼登记旧角色配置")]
    pub(crate) fn register_silver_wolf_999(&mut self, kit: SilverWolf999) -> Result<(), String> {
        self.check_silver_wolf_999()?;
        let owner = &self.allies[self.index].id;
        self.mechanics.silver_wolf_999 = Some((self.index, kit));
        self.mechanics
            .uninterruptible_extra_turns
            .insert(owner.clone());
        Ok(())
    }

    /// 将控制台的增伤和幸运一击伤害加成累加到当前实例的货币战争面板。
    ///
    /// `takeover` 依次提供幸运一击率加成和独立追加的减伤比例。缺少面板时返回错误。
    pub(crate) fn add_console_bonuses(
        &mut self,
        damage: f64,
        lucky_damage: f64,
        takeover: Option<(f64, f64)>,
    ) -> Result<(), String> {
        let panel = self
            .mechanics
            .currency_wars
            .get_mut(self.index)
            .ok_or("missing Silver Wolf LV.999 panel")?;
        panel.damage_bonus += damage;
        panel.lucky_hit_damage += lucky_damage;
        if let Some((rate, reduction)) = takeover {
            panel.lucky_hit_rate += rate;
            panel.reductions.push(reduction);
        }
        Ok(())
    }
}
