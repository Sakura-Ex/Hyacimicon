//! 为整队中的砂金·戏浪选择欢愉联动，登记动作、计数器和参演顺序。
use super::Reactions;
use crate::content::prelude::*;

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    scene.check_aventurine_sp()?;
    let mut kit = AventurineSp::common(input, team);
    if input.traces.b2 {
        let mut partners = scene.participants().filter_map(|(index, unit)| {
            (unit.id != scene.owner()
                && scene.line_row(index) == Some(BattleRow::Front)
                && team.paths.get(&unit.id) == Some(&CharacterPath::Elation))
            .then_some(unit.id)
        });
        let first = partners.next();
        let only_aha = first.is_some_and(|id| team.base_ids().get(&id) == Some(&1511))
            && partners.next().is_none();
        kit.reactions = Reactions::base(first.is_none(), only_aha);
        if first.is_some() {
            kit.team_elation = 0.2;
            kit.own_elation = 0.8;
        }
    }
    install_with(scene, input, kit, 0.)
}

/// 登记本体与玩法共用的动作和热意计数器。`borrow` 是阿哈时刻中借用阿哈面板加成的比例。
/// 同一持有者的计数器或参演规则重复时返回错误，整队组装放弃本次草稿。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    kit: AventurineSp,
    borrow: f64,
) -> Result<(), String> {
    super::install(scene, input, kit)?;
    for &key in &super::rules::KEYS {
        if scene.set_value(key.into(), 0.).is_some() {
            return Err(format!("duplicate variable {}", key.name()));
        }
    }
    if !scene.register_elation_skill(kit.elation_rules(borrow)) {
        return Err("duplicate Aventurine SP rules".into());
    }
    scene.register_aventurine_sp(kit)?;
    scene.register_performer(super::ELATION.name(), 156)
}
