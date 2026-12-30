//! 建场时核对插入行动和能力的优先级声明。
use super::*;

/// 核对声明使用的实际动作表。敌人可以到后续阶段才解锁动作，忆灵和变身有自己的表。
pub(super) fn validate_priorities(s: &Scenario) -> Result<(), String> {
    use ActionKind::{Basic, FollowUp, InsertEffects, Skill, Ultimate};
    let m = &s.mechanics;
    let has_action = |owner: UnitId, id: &str, kinds: &[ActionKind]| {
        let base = s
            .allies
            .get(owner.index())
            .or_else(|| s.enemy(owner))
            .or_else(|| memosprites::template(m, owner).map(|(_, s)| &s.unit))
            .map(|u| &u.actions)
            .or_else(|| {
                m.transformations
                    .values()
                    .find(|f| f.entity_id == owner)
                    .map(|f| &f.entity_actions)
            });
        let phases = m
            .enemy_phases
            .get(&owner)
            .into_iter()
            .flatten()
            .filter_map(|p| p.actions.as_ref());
        !id.trim().is_empty()
            && base
                .into_iter()
                .chain(phases)
                .flatten()
                .any(|a| a.id == id && kinds.contains(&a.kind))
    };
    for (&owner, rules) in &m.insert_action_priorities {
        for (index, rule) in rules.iter().enumerate() {
            let kinds: &[ActionKind] = match rule.kind {
                RequestKind::Ultimate | RequestKind::FreeUltimate => &[Ultimate],
                RequestKind::ExtraSkill => &[Skill],
                RequestKind::ExtraTurn => &[Basic, Skill],
                RequestKind::FollowUp | RequestKind::InsertEffects => &[],
            };
            if !has_action(owner, &rule.action, kinds)
                || rules[..index]
                    .iter()
                    .any(|r| r.kind == rule.kind && r.action == rule.action)
            {
                return Err(format!("invalid or duplicate insert_action_priorities[{owner:?}][{index}] for {:?} {:?}", rule.kind, rule.action));
            }
        }
    }
    for (&owner, rules) in &m.insert_abilities {
        for (id, rule) in rules {
            let kinds: &[ActionKind] = if rule.condition.is_some() {
                &[InsertEffects]
            } else {
                &[InsertEffects, FollowUp, Skill]
            };
            if !has_action(owner, id, kinds) {
                return Err(format!("invalid insert_abilities[{owner:?}][{id:?}]"));
            }
        }
    }
    Ok(())
}
