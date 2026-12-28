//! 4.8 Avatar_Xueyi_00_ComplexSkillAI。本体和 S2 前台共用预检和正式选敌。
mod generated_ai;
use super::*;

pub(super) fn install(scene: &mut CharacterSetup<'_>) {
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    generated_ai::install(scene, BASIC, SKILL, ULTIMATE, Element::Quantum);
}
