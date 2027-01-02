//! 只有执行中的实际选人写入快照。预告和资格检查沿用自己的只读路径。
use super::*;

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn capture_skill_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        selection: TargetSelection,
        trigger: Option<Target>,
        flags: u32,
    ) -> Result<(), String> {
        if self.event_depth != 0 || self.action_caster() != Some(actor) || self.cast.skill.is_none()
        {
            return Err("skill targets require the active caster".into());
        }
        let trigger = trigger
            .map(|target| {
                self.effect_binding(actor, action, target, TargetValidity::Living)?
                    .ok_or_else(|| "missing skill trigger".to_string())
            })
            .transpose()?;
        let (targets, frame) = self.select_group(actor, action, selection)?;
        // 只有显式重新取样才能用当前生命更新已绑定的中心。
        if let Some(id) = frame
            .primary
            .filter(|i| frame.from_primary || targets.as_slice().contains(i))
        {
            let life = self.unit_life(id);
            if let Some(skill) = self.cast.skill.as_mut() {
                skill.primary = Some(life);
                skill.anchor = frame.anchor;
            }
        }
        self.freeze_group(targets.as_slice(), frame);
        let attack = self.attack_snapshot().map(|a| a.id);
        let trigger = trigger.map(|id| self.unit_life(id));
        let attacker = self.unit_life(actor);
        let skill = self.cast.skill.as_mut().ok_or("missing skill snapshot")?;
        skill.flags = flags;
        if let Some(id) = trigger {
            skill.trigger = id;
        }
        if attack.is_some() {
            skill.attacker = attacker;
            skill.attack = attack;
        }
        Ok(())
    }

    pub(in crate::engine) fn remember_skill_group(
        &mut self,
        actor: UnitId,
        targets: &[UnitId],
        frame: state::TargetFrame,
    ) {
        if self.event_depth == 0
            && self.action_caster() == Some(actor)
            && self
                .cast
                .skill
                .as_ref()
                .is_some_and(|s| s.selected.is_none())
        {
            self.freeze_group(targets, frame);
        }
    }

    pub(in crate::engine) fn freeze_group(
        &mut self,
        targets: &[UnitId],
        frame: state::TargetFrame,
    ) {
        // 隐式展开只补名单。普通选区仍可遍历新生命，但快照保留起手中心及原阵位。
        let primary = self.cast.skill.as_ref().and_then(|s| s.primary);
        let mut ordered = targets.to_vec();
        ordered.sort_unstable_by_key(|&i| {
            (
                Some(i) != primary.map(state::UnitLife::id).or(frame.primary),
                formation_key(
                    self.units[i].position.unwrap_or(BattlePosition::Beyond),
                    self.observed_actor_index(i),
                ),
            )
        });
        let selected = ordered
            .into_iter()
            .map(|i| {
                primary
                    .filter(|life| life.id() == i)
                    .unwrap_or_else(|| self.unit_life(i))
            })
            .collect();
        if let Some(skill) = &mut self.cast.skill {
            skill.selected = Some(selected);
        }
    }
}
