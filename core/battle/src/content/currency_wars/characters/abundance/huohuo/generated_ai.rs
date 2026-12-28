// 由 battle-ai-codegen 从 4.8 藿藿 AI 生成，请修改来源后重新生成。
// Config/ConfigAI/ComplexSkillAIGlobalGroup/Avatar/Advanced/Avatar_Advanced_Huohuo_00_ComplexSkillAI.json
// Config/ConfigAI/ComplexSkillAIGlobalGroup/GridFight/4.7/Avatar_GridFight_S2_Huohuo_00_ComplexSkillAI.json
// Config/ConfigCharacter/BattleEvent/GridFight/4.7/AvatarConfig/BattleEvent_GridFight_S2_Huohuo_00_Config.json
// Config/ConfigAI/ComplexSkillAIGlobalGroup/Avatar/Avatar_Pela_00_ComplexSkillAI.json
// Config/ConfigAI/ComplexSkillAIGlobalGroup/Global_FactorGroups.json
// Config/ConfigCharacter/Avatar/Advanced/Avatar_Advanced_Huohuo_00_Config.json
// Config/ConfigCharacter/GridFight/4.7/Avatar_GridFight_S2_Huohuo_00_Config.json
// 动作、评分组与治疗标签 SHA-256 fbc09c486859fed3b55e0474c57a719e0bccc23fb25a15cc6bfc5c88d27b1d83

use super::{priority, ActionKey, CharacterSetup, SingleAttackScoring, SKILL, ULT};

/// Skill03 对应本形态唯一的终结技，优先级按持有者登记。
pub(super) const ULTIMATE: ActionKey = ULT;

pub(super) fn install(scene: &mut CharacterSetup<'_>) {
    scene.set_automatic();
    scene
        .auto_precheck(&[], &[SKILL], true)
        .tags
        .insert(crate::model::AutoTag::HealingSkill);
    scene.register_blast(
        SKILL,
        crate::elements::Element::Wind,
        [10, 10, 0],
        false,
        SingleAttackScoring::EnemyBuffs,
    );
    scene.set_auto_ultimate_priority(priority::AutoUltimate::AddTeamSp);
}
