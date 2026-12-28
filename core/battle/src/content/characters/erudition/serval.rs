//! 希露瓦（1103）的雷属性攻击、触电和按目标触发的附加伤害。
//! 4.8.0 dde48a738 Avatar_Serval_00_Ability、AvatarSkillConfig 110301–07、
//! AvatarRankConfig 110301–06、AvatarSkillTreeConfig 1103101–03。
mod generated_ai;
mod generated_bonuses;
mod generated_keys;
mod generated_properties;
mod generated_skills;

use crate::{
    content::{
        characters::{
            attack_hit, n, skill_growth_steps as growth,
            support::{change, grant as apply},
        },
        prelude::*,
    },
    elements::{DamageElement, Element},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use generated_bonuses as bonus;
use generated_keys::{BASIC, E6};
pub(crate) use generated_keys::{SKILL, ULTIMATE};
use generated_skills::Params;
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

pub(crate) const SHOCK: ModifierKey = ModifierKey::new("serval.shock");
const MAZE: ModifierKey = ModifierKey::new("serval.technique_shock");
const THUNDER: DamageElement = DamageElement::Fixed {
    element: Element::Thunder,
};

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

fn basic(input: &CharacterBuild, p: &Params) -> Action {
    let mut effects = hit(
        input,
        AbilityTarget,
        AttackType::Direct,
        p.basic,
        p.basic_stance,
    );
    if input.eidolons >= 1 {
        effects.push(area(
            TargetArea::Splash,
            true,
            hit(
                input,
                ContextTarget,
                AttackType::Direct,
                p.basic * bonus::E1_SPLASH,
                p.basic_stance,
            ),
        ));
    }
    Action {
        id: BASIC.into(),
        kind: ActionKind::Basic,
        sp_gain: p.basic_sp_gain,
        sp_cost: 0,
        energy_cost: 0.,
        energy_gain: p.basic_energy,
        effects,
    }
}

fn skill(input: &CharacterBuild, p: &Params) -> Action {
    let g = growth(input.levels.skill + 2 * u8::from(input.eidolons >= 3));
    let [direct, _, splash] = p.skill_stance;
    let mut effects = hit(
        input,
        AbilityTarget,
        AttackType::Direct,
        0.7 + 0.07 * g,
        direct / 3.,
    );
    effects.push(area(
        TargetArea::Splash,
        false,
        hit(
            input,
            ContextTarget,
            AttackType::Direct,
            0.3 + 0.03 * g,
            splash / 3.,
        ),
    ));
    // 战技挂电后由动作统一分派 OnAfterAttack，新触电也参与本次天赋。
    let chance = p.shock_chance
        + if input.traces.b1 {
            bonus::SHOCK_CHANCE_BONUS
        } else {
            0.
        };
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
        sp_cost: p.skill_sp_cost,
        energy_cost: 0.,
        energy_gain: p.skill_energy,
        effects,
    }
}

fn ultimate(input: &CharacterBuild, p: &Params) -> Action {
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
                else_effects: vec![shock(ContextTarget, bonus::E4_CHANCE)],
            }],
        ));
    }
    effects.extend(hit(
        input,
        AllEnemies,
        AttackType::Ultimate,
        1.08 + 0.072 * growth(level),
        p.ultimate_stance,
    ));
    effects.push(Effect::ExtendDot {
        target: AllEnemies,
        element: Element::Thunder,
        turns: p.extend_turns as u32,
    });
    effects.push(Effect::AttackFinish);
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_gain: 0,
        sp_cost: 0,
        energy_cost: p.ultimate_cost,
        energy_gain: p.ultimate_energy,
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
        then_effects.push(energy(bonus::E2_ENERGY));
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
    property: PropertyChange,
    clock: Option<(BattleEvent, u32)>,
    status: Option<StatusRule>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties: vec![property],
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
        change(Property::Dot(Element::Thunder), ratio),
        Some((BattleEvent::NormalTurnStartEnd, turns)),
        Some(StatusRule {
            kind: StatusKind::Debuff,
            dispellable: true,
            chance,
        }),
    )
}

fn passive(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    p: &Params,
) -> Result<(), String> {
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
            change(
                Property::DamageBonusAgainstDot(Element::Thunder),
                bonus::E6_DAMAGE,
            ),
            None,
            None,
        )?;
        opening.push(apply(E6, SelfUnit));
    }
    if input.traces.b2 {
        opening.push(energy(bonus::OPENING_ENERGY));
    }
    if input.traces.b3 {
        let (attack, property) = generated_properties::attack();
        define(
            scene,
            attack,
            property,
            Some((BattleEvent::TurnEnd, bonus::ATTACK_TURNS as u32)),
            None,
        )?;
        scene.add_trigger(trigger(
            scene.owner(),
            BattleEvent::Kill,
            vec![apply(attack, SelfUnit)],
        ));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    if input.technique {
        dot(
            scene,
            MAZE,
            p.maze_shock,
            p.maze_turns as u32,
            Some(Chance::Base(p.maze_chance)),
        )?;
        let damage = area(
            TargetArea::All,
            true,
            hit(input, ContextTarget, AttackType::Maze, p.maze_hit, 0.),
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

fn install_automatic(scene: &mut CharacterSetup<'_>, input: &CharacterBuild) {
    generated_ai::install(scene, BASIC, SKILL, Element::Thunder);
    // S2 将邻位 60% 换成固定分。两套战技都有 20% 战技点项，抵消余量中的 20 分。
    scene.prefer_weighted_blast(
        SKILL,
        Element::Thunder,
        if input.id == 110302 {
            generated_ai::FRONT_SKILL
        } else {
            generated_ai::BASE_SKILL
        },
    );
    scene.auto_blast_attack(
        SKILL,
        AutoBlastAttack {
            attack: BASIC.into(),
            precheck: None,
            by_sp: generated_ai::BY_SP.to_vec(),
        },
    );
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
}

pub(crate) fn install_basic_and_passives(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    install_automatic(scene, input);
    let p = generated_skills::resolve(input);
    scene.add_action(basic(input, &p));
    passive(scene, input, &p)
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    check_ultimate(scene)?;
    install_automatic(scene, input);
    let p = generated_skills::resolve(input);
    // 110302 触电与直伤分别成长，等级已由 CharacterBuild 校验。
    dot(scene, SHOCK, p.shock_ratio, p.shock_turns as u32, None)?;
    scene.set_actions(vec![
        skill(input, &p),
        ultimate(input, &p),
        basic(input, &p),
    ]);
    passive(scene, input, &p)
}
