//! 学习对象的合法范围和自动选友。
use super::*;

/// 前后台共用终结技目标范围，均可指定除自身以外的前台角色。
fn models(scene: &CharacterSetup<'_>) -> Vec<UnitId> {
    let owner = scene.owner();
    scene
        .participants()
        .filter_map(|(i, unit)| {
            (unit.id != owner && scene.line_row(i) == Some(BattleRow::Front)).then_some(unit.id)
        })
        .collect()
}

/// 登记自动选招与选友分值，返回开场秘技的学习目标。指定的队员不在候选中时返回错误。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    kit: &Kit,
) -> Result<Option<UnitId>, String> {
    let owner = scene.owner();
    let power = |id| {
        team.input
            .scores
            .get(&id)
            .map_or(0., |s| s.carry_weight.max(0.))
    };
    let carry = |id| team.damage_carry_for(id).unwrap_or(1.).max(0.);
    let is_elation = |id| team.paths.get(&id) == Some(&CharacterPath::Elation);
    let total: f64 = scene.participants().map(|(_, unit)| power(unit.id)).sum();
    let mut candidates = models(scene);
    let opening = if kit.back {
        candidates.sort_by(|&a, &b| {
            is_elation(a)
                .cmp(&is_elation(b))
                .then_with(|| carry(a).min(10.).total_cmp(&carry(b).min(10.)))
                .then_with(|| power(a).total_cmp(&power(b)))
                .then_with(|| scene.line_slot(b.index()).cmp(&scene.line_slot(a.index())))
        });
        for (i, &id) in candidates.iter().enumerate() {
            if scene.set_target_score(id, (i + 1) as f64).is_some() {
                return Err(format!("duplicate Pearl opening score for {id:?}"));
            }
        }
        None
    } else if b.technique || b.technique_uses > 0 {
        let target = team.input.initiator.filter(|&id| id != owner);
        if let Some(id) = target {
            if !candidates.contains(&id) {
                return Err(format!("invalid Pearl technique target {id:?}"));
            }
        }
        target
    } else {
        None
    };
    let weights = candidates
        .into_iter()
        .map(|id| {
            let share = if total > 0. { power(id) / total } else { 0. };
            let weight = if kit.back {
                10.
            } else {
                let tag = carry(id).min(100.);
                let factor = if tag < 10. {
                    0.01 + 0.099 * tag
                } else {
                    tag * 0.1
                };
                1.2 * factor
            };
            let path = if is_elation(id) { 500. } else { 0. };
            (id, path + weight * (60. + 40. * share))
        })
        .collect();
    scene.target_other_character(ULTIMATE, true);
    scene.set_ally_preference(ULTIMATE, weights, None);
    scene.set_auto_ultimate_priority(priority::AutoUltimate::Buff);
    if kit.back {
        scene.auto_precheck(&[], &[ELATION_BASIC], true);
    } else {
        scene.prefer_common_attack(BASIC, Element::Ice, [50, 30], false);
        scene.auto_precheck(&[SKILL], &[BASIC, ELATION_BASIC, ENHANCED], true);
        // 生命比例从半血起覆盖为零分，低于半血时两档好活评分均高于普攻。
        let below_half = f64::from_bits(0.5_f64.to_bits() - 1);
        scene.auto_heal(
            SKILL,
            AutoHeal::AtMostOnRow {
                row: BattleRow::Front,
                limit: below_half,
            },
        );
        for (key, status, active) in [
            (BASIC, DEEP_LEARNING, false),
            (ELATION_BASIC, ELATION_MODEL, true),
            (ENHANCED, OTHER_MODEL, true),
        ] {
            if !scene.require_action_modifier(key.name(), status.name(), active) {
                return Err(format!("duplicate Pearl basic requirement {}", key.name()));
            }
        }
    }
    Ok(opening)
}
