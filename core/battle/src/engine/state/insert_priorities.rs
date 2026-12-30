//! 建场时核对插入行动和能力的优先级声明。
use super::*;

/// 核对声明使用的实际动作表。敌人可以到后续阶段才解锁动作，忆灵和变身有自己的表。
pub(super) fn validate_priorities<'a>(
    m: &Mechanics,
    units: &[CombatUnit<'a>],
    phases: &BTreeMap<(UnitId, usize), ActionTable<'a>>,
) -> Result<(), String> {
    let actions = |owner: UnitId| {
        units
            .get(owner.index())
            .into_iter()
            .map(|unit| &unit.spec.actions)
            .chain(
                phases
                    .range((owner, 0)..=(owner, usize::MAX))
                    .map(|(_, table)| table),
            )
            .flat_map(ActionTable::iter)
    };
    for (&owner, rules) in &m.insert_action_priorities {
        for (index, rule) in rules.iter().enumerate() {
            if rule.action.trim().is_empty()
                || !actions(owner).any(|a| rule.matches_action(a))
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
            if id.trim().is_empty() || !actions(owner).any(|a| a.id == *id && rule.accepts(a.kind))
            {
                return Err(format!("invalid insert_abilities[{owner:?}][{id:?}]"));
            }
        }
    }
    Ok(())
}
