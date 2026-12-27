//! 流萤（1310）。4.8.0 正式服 1d1c113d0 的 Avatar_Advanced_Sam_00_Ability、
//! AvatarSkillConfig 1131001–09、AvatarSkillTreeConfig 11310101–03 与 AvatarRankConfig 1131001–06。
//! 本体用独立倒计时退出完全燃烧。玩法前台沿用强化攻击和星魂，另行提供终结技。
mod actions;
mod generated_ai;
mod talent;

use crate::{
    content::characters::{attack_damage, attack_hit, n, skill_growth_steps as growth},
    content::prelude::*,
    elements::Element,
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, ContextTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("firefly.basic");
const SKILL: ActionKey = ActionKey::new("firefly.skill");
const ULTIMATE: ActionKey = ActionKey::new("firefly.ultimate");
const ENHANCED_BASIC: ActionKey = ActionKey::new("firefly.enhanced_basic");
const ENHANCED_SKILL: ActionKey = ActionKey::new("firefly.enhanced_skill");
const TECHNIQUE: ActionKey = ActionKey::new("firefly.technique");
const COMBUSTION: ModifierKey = ModifierKey::new("firefly.combustion");
const GUARD: ModifierKey = ModifierKey::new("firefly.guard");
const CONVERSION: ModifierKey = ModifierKey::new("firefly.conversion");
const VULNERABLE: ModifierKey = ModifierKey::new("firefly.break_vulnerability");
const PIERCE: ModifierKey = ModifierKey::new("firefly.pierce");
const SUPER: ModifierKey = ModifierKey::new("firefly.super_break");
const TIMER: TimerKey = TimerKey::new("firefly.remaining_av");
const REMAINING_AV: VariableKey = VariableKey::new(2, TIMER.name());
const DELAYS: VariableKey = VariableKey::new(0, "firefly.delays");
const EXTRA: VariableKey = VariableKey::new(1, "firefly.extra_turn_used");

/// 秘技、强化战技和玩法终结技共享同一来源的两回合火弱点。
pub(crate) const FIRE_WEAKNESS: ModifierKey = ModifierKey::new("firefly.fire_weakness");

/// 前台常驻完全燃烧时替换的两项技能参数。
pub(crate) struct Rules {
    /// 按当前速度计算的额外基础削韧，普攻标准削韧为 10。
    pub stance: Expr,
    /// 前台终结技的攻击效果，动作统一收取能量并回能。
    pub ultimate: Vec<Effect>,
}

fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

fn times(left: Expr, value: f64) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: n(value).into(),
    }
}

fn compare(left: Expr, comparison: Comparison, threshold: f64) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right: n(threshold),
    }
}

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn burning() -> Condition {
    Condition::HasModifier {
        id: COMBUSTION.into(),
        target: SelfUnit,
    }
}

fn grant(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

fn remove(id: ModifierKey) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target: SelfUnit,
        from_any_source: false,
    }
}

fn timer(remaining_av: Expr) -> Effect {
    Effect::SetTimer {
        key: TIMER.into(),
        speed: 70.,
        remaining_av,
    }
}

/// 合并组装面板和实时加成，供本体强化战技、行迹及玩法终结技读取。
pub(crate) fn break_effect(b: &CharacterBuild) -> Expr {
    add(
        n(b.break_damage.map_or(0., |p| p.break_effect)),
        Expr::Attribute {
            stat: Attribute::BreakEffect,
            read: Read::Total,
        },
    )
}

/// 安装本体的普通动作、变身终结技和强化动作。
pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    install_with(scene, b, None)
}

/// 本体的动作权限同时约束自动选招、手动指令和额外回合。前台仅装入常驻形态的三招。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    rules: Option<&Rules>,
) -> Result<(), String> {
    talent::install(scene, b, rules.is_some())?;
    scene.auto_precheck(&[ENHANCED_SKILL], &[ENHANCED_BASIC, ENHANCED_SKILL], true);
    let mut list = Vec::new();
    if rules.is_none() {
        for key in [BASIC, SKILL, ULTIMATE, ENHANCED_BASIC, ENHANCED_SKILL] {
            if !scene.require_action_modifier(
                key.name(),
                COMBUSTION.name(),
                matches!(key, ENHANCED_BASIC | ENHANCED_SKILL),
            ) {
                return Err(format!("conflicting Firefly action {}", key.name()));
            }
        }
        generated_ai::install(scene, BASIC, SKILL);
        scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
        for key in [SKILL, BASIC] {
            scene.prefer_weighted_blast(key, Element::Fire, generated_ai::DIRECT);
        }
        list.extend(actions::normal(b));
    }
    // Avatar_Sam_00_ComplexSkillAI 的三种单攻共用 BasePp_Sam_SingleAttack。
    scene.prefer_weighted_blast(ENHANCED_BASIC, Element::Fire, generated_ai::DIRECT);
    // Skill21Groups 先按强度、弱点和邻位评分，LockWeakness 再压低锁韧目标的优先级。
    let enhanced_skill = actions::enhanced(b, rules, true);
    scene.score_enemy_attack(
        &enhanced_skill,
        Element::Fire,
        generated_ai::IMPLANT,
        SingleAttackScoring::ImplantBlast,
    );
    list.push(enhanced_skill);
    list.push(actions::enhanced(b, rules, false));
    list.push(actions::ultimate(b, rules));
    if b.technique {
        list.push(actions::technique(b));
        scene.add_wave_opening(
            priority::EnterBattle::CharacterDamage,
            vec![Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some(TECHNIQUE.into()),
                target: SelfUnit,
            }],
        );
    }
    scene.set_actions(list);
    Ok(())
}
