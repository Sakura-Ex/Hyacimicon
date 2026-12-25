//! 翡翠后台形态的面板、角色变量和签约评分登记。
use super::{jade, ScopedModifier, IN_FOLLOW};
use crate::{content::prelude::*, elements::Element};

const CORRECTION: f64 = 0.75;
const PER_EIDOLON: f64 = 0.05;

/// 按整队输入设置翡翠的后台面板，并登记前台候选人的收债评分。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let (front, back) = super::strength(input.stars)?;
    scene.set_panel_base(Some(front), Some(back), CORRECTION, PER_EIDOLON)?;
    let owner = scene.owner();
    let in_row = |i, row| scene.line_row(i) == Some(row);
    let jade = scene.unit();
    let energy = jade.max_energy;
    let eidolons = scene.panel().map_or(0, |p| p.eidolons);
    if !in_row(scene.index(), BattleRow::Back)
        || !jade.actions.is_empty()
        || !energy.is_finite()
        || energy <= 0.0
        || eidolons > 6
        || scene.has_ultimate_resource()
    {
        return Err(format!(
            "incompatible Jade back configuration for {owner:?}"
        ));
    }
    // 开战和重签按当时的阵位选择收债人，组装时先确认有存活的前台队员。
    if !scene
        .participants()
        .any(|(i, u)| in_row(i, BattleRow::Front) && u.initial_hp > 0.0)
    {
        return Err("Jade requires a living front character as Debt Collector".into());
    }
    let scores = scene
        .participants()
        .filter(|(i, _)| in_row(*i, BattleRow::Front))
        .filter_map(|(_, unit)| team.input.scores.get_key_value(&unit.id));
    let kit = super::back(owner, input.stars, energy, eidolons, scores)?;
    // 装备回调结束后按显式站位同步面板排位。
    scene.sync_panel_row();
    scene.set_automatic();
    // 4.8 的后台普攻追加 DefaultAttack，给当前生命最低的首名候选加一分。
    scene.prefer_weak_break_blast(jade::BASIC, Element::Quantum, true);
    for key in [jade::CHARGE, jade::ENHANCED, jade::PAWN, IN_FOLLOW] {
        scene.set_variable(key, 0.)?;
    }
    // 评分绑定候选人的实例编号，由通用选人逻辑按当时的在场名单读取。
    for (target, score) in kit.scores {
        if scene.set_value(target_score_key(&target), score).is_some() {
            return Err(format!("conflicting Jade target score for {target:?}"));
        }
    }
    for (key, definition) in kit.modifiers {
        let id = ScopedModifier {
            owner: scene.owner(),
            key,
        }
        .id();
        scene
            .register_modifier(&id, definition, None)
            .map_err(|id| format!("conflicting Jade modifier {id}"))?;
    }
    scene.add_opening(priority::EnterBattle::CharacterInsert, kit.opening);
    scene.set_insert_ability_priority(jade::FOLLOW_UP.name(), InsertAbilityPriority::Attack);
    scene.add_triggers(kit.triggers);
    scene.add_persistent_listener(kit.charged.0, kit.charged.1);
    scene.set_actions(kit.actions.into());
    Ok(())
}
