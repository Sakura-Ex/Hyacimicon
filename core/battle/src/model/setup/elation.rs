use super::*;

impl CharacterSetup<'_> {
    pub(crate) fn register_elation_skill(&mut self, rules: ElationSkillRules) -> bool {
        self.mechanics
            .elation_skills
            .insert(self.allies[self.index].id.clone(), rules)
            .is_none()
    }

    // 装配前优先报告重复角色。三个单例的写入入口也要防止覆盖已有持有者。
    pub(crate) fn check_aventurine_sp(&self) -> Result<(), String> {
        if self.mechanics.aventurine_sp.is_some() {
            return Err("duplicate Aventurine SP in lineup".into());
        }
        Ok(())
    }

    pub(crate) fn register_aventurine_sp(&mut self, kit: AventurineSp) -> Result<(), String> {
        self.check_aventurine_sp()?;
        self.mechanics.aventurine_sp = Some((self.allies[self.index].id.clone(), kit));
        Ok(())
    }

    pub(crate) fn check_yao_guang(&self) -> Result<(), String> {
        if self.mechanics.yao_guang.is_some() {
            return Err("duplicate Yao Guang in lineup".into());
        }
        Ok(())
    }

    pub(crate) fn register_yao_guang(&mut self, mut kit: YaoGuang) -> Result<(), String> {
        self.check_yao_guang()?;
        kit.owner.clone_from(&self.allies[self.index].id);
        self.mechanics.yao_guang = Some(kit);
        Ok(())
    }

    pub(crate) fn check_silver_wolf_999(&self) -> Result<(), String> {
        if self.mechanics.silver_wolf_999.is_some() {
            return Err("duplicate Silver Wolf LV.999 in lineup".into());
        }
        Ok(())
    }

    pub(crate) fn register_silver_wolf_999(
        &mut self,
        kit: SilverWolf999,
        score: &str,
        threshold: f64,
    ) -> Result<(), String> {
        self.check_silver_wolf_999()?;
        let owner = &self.allies[self.index].id;
        self.mechanics.silver_wolf_999 = Some((self.index, kit));
        self.mechanics
            .dynamic_ultimate_thresholds
            .insert(owner.clone(), (score.into(), threshold));
        self.mechanics
            .uninterruptible_extra_turns
            .insert(owner.clone());
        Ok(())
    }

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
