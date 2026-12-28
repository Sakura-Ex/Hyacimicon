// 由 battle-ai-codegen 从 4.8 藿藿 AI 生成，请修改来源后重新生成。
// Config/ConfigAI/ComplexSkillAIGlobalGroup/Avatar/Advanced/Avatar_Advanced_Huohuo_00_ComplexSkillAI.json
// Config/ConfigAI/ComplexSkillAIGlobalGroup/GridFight/4.7/Avatar_GridFight_S2_Huohuo_00_ComplexSkillAI.json
// Config/ConfigCharacter/BattleEvent/GridFight/4.7/AvatarConfig/BattleEvent_GridFight_S2_Huohuo_00_Config.json
// Config/ConfigAI/ComplexSkillAIGlobalGroup/Avatar/Avatar_Pela_00_ComplexSkillAI.json
// Config/ConfigAI/ComplexSkillAIGlobalGroup/Global_FactorGroups.json
// Config/ConfigCharacter/Avatar/Advanced/Avatar_Advanced_Huohuo_00_Config.json
// Config/ConfigCharacter/GridFight/4.7/Avatar_GridFight_S2_Huohuo_00_Config.json
// 动作、评分组与治疗标签 SHA-256 fbc09c486859fed3b55e0474c57a719e0bccc23fb25a15cc6bfc5c88d27b1d83

use super::{priority, ActionKey, AutoHeal, CharacterSetup, Team, BASIC, SKILL, TURNS, ULT};

/// Skill03 对应本形态唯一的终结技，优先级按持有者登记。
pub(super) const ULTIMATE: ActionKey = ULT;

pub(super) fn install(scene: &mut CharacterSetup<'_>, team: &Team) {
    scene.prefer_common_attack(BASIC, crate::elements::Element::Wind, [25, 50], false);
    scene.set_ally_target(SKILL.name(), None);
    scene
        .auto_precheck(&[SKILL], &[BASIC], true)
        .tags
        .insert(crate::model::AutoTag::HealingSkill);
    scene.auto_heal(SKILL, AutoHeal::Adjacent { turns: TURNS.id() });
    for (id, weight) in team.carry_weights(|_| true) {
        scene.set_target_score(id, weight);
    }
    scene.set_auto_ultimate_priority(priority::AutoUltimate::AddTeamSp);
}
