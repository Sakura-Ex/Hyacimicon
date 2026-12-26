//! 希露瓦（1103）的雷属性攻击、触电和按目标触发的附加伤害。
//! 4.8.0 1d1c113d0 Avatar_Serval_00_Ability、AvatarSkillConfig 110301–07、
//! AvatarRankConfig 110301–06、AvatarSkillTreeConfig 1103101–03。
use crate::{
    content::characters::{attack_hit, skill_growth_steps as growth},
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("serval.basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("serval.skill");
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("serval.ultimate");
pub(crate) const SHOCK: ModifierKey = ModifierKey::new("serval.shock");
const MAZE: ModifierKey = ModifierKey::new("serval.technique_shock");
const ATTACK: ModifierKey = ModifierKey::new("serval.attack");
const E6: ModifierKey = ModifierKey::new("serval.e6");
const THUNDER: DamageElement = DamageElement::Fixed {
    element: Element::Thunder,
};

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target,
    }
}

fn energy(amount: f64) -> Effect {
    Effect::RegenerateEnergy {
        amount: n(amount),
        target: SelfUnit,
    }
}

fn shocked() -> Condition {
    Condition::HasDot {
        target: ContextTarget,
        element: Element::Thunder,
    }
}

fn area(area: TargetArea, random_one: bool, effects: Vec<Effect>) -> Effect {
    let mut selection = TargetSelection::new(TargetSide::Opposing);
    selection.area = area;
    if random_one {
        selection.order = TargetOrder::Random;
        selection.count = Some(1);
    }
    Effect::WithTargets { selection, effects }
}

/// 两种形态共用雷伤与削韧。倍率和具体命中顺序由技能决定。
pub(crate) fn hit(
    input: &CharacterBuild,
    target: Target,
    attack_type: AttackType,
    ratio: f64,
    stance: f64,
) -> Vec<Effect> {
    attack_hit(
        Element::Thunder,
        target,
        attack_type,
        n(ratio),
        stance,
        input.break_damage.filter(|_| stance > 0.),
    )
}

/// 战技和秘技同属 CharacterSkill。命中后才替换本人的秘技触电。
pub(crate) fn shock(target: Target, chance: f64) -> Effect {
    Effect::Chance {
        target,
        chance: Chance::Base(chance),
        effects: vec![
            Effect::RemoveModifier {
                id: MAZE.into(),
                from_any_source: false,
                target: ContextTarget,
            },
            apply(SHOCK, ContextTarget),
        ],
    }
}

fn basic(input: &CharacterBuild) -> Action {
    let level = input.levels.basic + u8::from(input.eidolons >= 3);
    let ratio = 0.5 + 0.1 * f64::from(level - 1);
    let mut effects = hit(input, AbilityTarget, AttackType::Direct, ratio, 10.);
    if input.eidolons >= 1 {
        effects.push(area(
            TargetArea::Splash,
            true,
            hit(input, ContextTarget, AttackType::Direct, ratio * 0.6, 10.),
        ));
    }
    Action {
        id: BASIC.into(),
        kind: ActionKind::Basic,
        sp_gain: 1,
        sp_cost: 0,
        energy_cost: 0.,
        energy_gain: 20.,
        effects,
    }
}

fn skill(input: &CharacterBuild, level: u8) -> Action {
    let g = growth(level);
    let mut effects = hit(
        input,
        AbilityTarget,
        AttackType::Direct,
        0.7 + 0.07 * g,
        20.,
    );
    effects.push(area(
        TargetArea::Splash,
        false,
        hit(
            input,
            ContextTarget,
            AttackType::Direct,
            0.3 + 0.03 * g,
            10.,
        ),
    ));
    // 战技挂电后由动作统一分派 OnAfterAttack，新触电也参与本次天赋。
    let chance = if input.traces.b1 { 1. } else { 0.8 };
    effects.push(area(
        TargetArea::Blast,
        false,
        vec![shock(ContextTarget, chance)],
    ));
    effects.push(Effect::AttackFinish);
    Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_gain: 0,
        sp_cost: 1,
        energy_cost: 0.,
        energy_gain: 30.,
        effects,
    }
}

fn ultimate(input: &CharacterBuild) -> Action {
    let level = input.levels.ultimate + 2 * u8::from(input.eidolons >= 5);
    let mut effects = Vec::new();
    // 四魂在直伤前补缺，伤害后再延长全部来源的触电，包含本击造成的击破。
    if input.eidolons >= 4 {
        effects.push(area(
            TargetArea::All,
            false,
            vec![Effect::Conditional {
                condition: shocked(),
                then_effects: vec![],
                else_effects: vec![shock(ContextTarget, 1.)],
            }],
        ));
    }
    effects.extend(hit(
        input,
        AllEnemies,
        AttackType::Ultimate,
        1.08 + 0.072 * growth(level),
        20.,
    ));
    effects.push(Effect::ExtendDot {
        target: AllEnemies,
        element: Element::Thunder,
        turns: 2,
    });
    effects.push(Effect::AttackFinish);
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_gain: 0,
        sp_cost: 0,
        energy_cost: 100.,
        energy_gain: 5.,
        effects,
    }
}

/// 在整次攻击完成后遍历所有触电目标。同一目标持有多个来源的触电时只结算一次。
fn talent(input: &CharacterBuild) -> Effect {
    let level = input.levels.talent + 2 * u8::from(input.eidolons >= 5);
    let mut then_effects = vec![Effect::AdditionalDamage {
        from_context: false,
        scale: Scale::Attack,
        ratio: n(0.36 + 0.036 * growth(level)),
        flat: n(0.),
        element: THUNDER,
        attack_type: AttackType::Pursued,
        can_crit: true,
        target: ContextTarget,
        counts_as_hit: false,
    }];
    if input.eidolons >= 2 {
        then_effects.push(energy(4.));
    }
    // OnAfterAttack 遍历所有触电敌人，包括主攻击范围以外的目标。
    area(
        TargetArea::All,
        false,
        vec![Effect::Conditional {
            condition: shocked(),
            then_effects,
            else_effects: vec![],
        }],
    )
}

fn define(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    property: Property,
    value: f64,
    clock: Option<(BattleEvent, u32)>,
    status: Option<StatusRule>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties: vec![PropertyChange {
                    property,
                    value: n(value),
                }],
                lifetime: clock.map(|(event, ticks)| Lifetime {
                    event,
                    ticks,
                    unit: TickUnit::Owner,
                }),
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
            },
            status,
        )
        .map_err(|id| format!("conflicting Serval modifier {id}"))
}

fn dot(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    ratio: f64,
    turns: u32,
    chance: Option<Chance>,
) -> Result<(), String> {
    define(
        scene,
        id,
        Property::Dot(Element::Thunder),
        ratio,
        Some((BattleEvent::NormalTurnStartEnd, turns)),
        Some(StatusRule {
            kind: StatusKind::Debuff,
            dispellable: true,
            chance,
        }),
    )
}

fn passive(scene: &mut CharacterSetup<'_>, input: &CharacterBuild) -> Result<(), String> {
    let trigger = |owner: UnitId, event, effects| Trigger {
        owner: owner.into(),
        event,
        subject: Some(owner.into()),
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    };
    // S2 新增 SkillPC01，仍保留 SkillP01 的 Avatar_Serval_PassiveSkill01。
    scene.add_trigger(trigger(
        scene.owner(),
        BattleEvent::AfterAttack,
        vec![talent(input)],
    ));
    let mut opening = Vec::new();
    if input.eidolons >= 6 {
        define(
            scene,
            E6,
            Property::DamageBonusAgainstDot(Element::Thunder),
            0.3,
            None,
            None,
        )?;
        opening.push(apply(E6, SelfUnit));
    }
    if input.traces.b2 {
        opening.push(energy(15.));
    }
    if input.traces.b3 {
        define(
            scene,
            ATTACK,
            Property::AttackAddedRatio,
            0.2,
            Some((BattleEvent::TurnEnd, 2)),
            None,
        )?;
        scene.add_trigger(trigger(
            scene.owner(),
            BattleEvent::Kill,
            vec![apply(ATTACK, SelfUnit)],
        ));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    if input.technique {
        dot(scene, MAZE, 0.5, 3, Some(Chance::Base(1.)))?;
        let damage = area(
            TargetArea::All,
            true,
            hit(input, ContextTarget, AttackType::Maze, 0.5, 0.),
        );
        // DamagePerformFinish 先让天赋结算已有触电，再给全体判定秘技触电。
        scene.add_opening(
            priority::EnterBattle::CharacterDamage,
            vec![damage, Effect::AttackFinish, apply(MAZE, AllEnemies)],
        );
    }
    Ok(())
}

pub(crate) fn check_ultimate(scene: &CharacterSetup<'_>) -> Result<(), String> {
    if scene.has_ultimate_resource() {
        return Err(format!("conflicting Serval ultimate for {}", scene.owner()));
    }
    Ok(())
}

pub(crate) fn install_basic_and_passives(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    scene.add_action(basic(input));
    passive(scene, input)
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    check_ultimate(scene)?;
    let level = input.levels.skill + 2 * u8::from(input.eidolons >= 3);
    // 110302 触电与直伤分别成长，等级已由 CharacterBuild 校验。
    let ratio = [
        0.4, 0.44, 0.48, 0.52, 0.56, 0.62, 0.7, 0.8, 0.92, 1.04, 1.092, 1.144,
    ][usize::from(level - 1)];
    dot(scene, SHOCK, ratio, 2, None)?;
    scene.set_actions(vec![skill(input, level), ultimate(input)]);
    install_basic_and_passives(scene, input)
}
