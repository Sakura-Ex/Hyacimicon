//! S2 后台不死途的面板、动作和选敌设置。
mod generated_ai;
use crate::{
    content::characters::hunt::ashveil::{register_rules, SKILL, ULTIMATE},
    content::prelude::*,
    elements::Element,
};

/// 后台战技和终结技都优先选择饲饵。4.8 的 BE_DefaultAttack 另给当前生命最低者
/// 加一分。终结技还叠加普通单攻分，其群攻伤害仍覆盖所有可选敌人。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    let enemies = u32::try_from(scene.max_wave_size()).map_err(|_| "enemy count exceeds u32")?;
    let kit = super::back(input, scene.unit().max_energy, enemies)?;
    register_rules(scene, kit.modifiers, kit.charge, &kit.bait_actions)?;
    scene.set_panel_base(Some(kit.front), Some(kit.back), 0.5, 0.)?;
    scene.set_automatic();
    // 后台 Skill02 没有预检，免耗且没有普攻备选。
    generated_ai::install(scene, SKILL, ULTIMATE, Element::Thunder);
    scene.add_opening(priority::EnterBattle::CharacterBuff, kit.opening);
    scene.add_triggers(kit.triggers);
    scene.set_actions(kit.actions);
    Ok(())
}
