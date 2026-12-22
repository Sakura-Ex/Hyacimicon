//! 4.7 dfdfe3337 AvatarSkillConfig 130401–04/07、AvatarSkillTreeConfig、
//! AvatarRankConfig、Avatar_Aventurine_00_Ability。玩法倍率由对应形态提供。
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Read},
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllAllies, ContextTarget, EventSource, SelfUnit};
pub(crate) const SKILL: &str = "aventurine.skill";
pub(crate) const ULT: &str = "aventurine.ultimate";
pub(crate) const FOLLOW: &str = "aventurine.follow_up";
pub(crate) const POINTS: &str = "aventurine.points";
pub(crate) const SHIELD: u32 = 130402;
const ALLY_COUNT: &str = "aventurine.ally_count";
const INSERT: &str = "aventurine.insert";
const COIN: &str = "aventurine.coin";
const CRIT: &str = "aventurine.unnerved";
const RES: &str = "aventurine.res_down";
const DEF: &str = "aventurine.defense";
const PASSIVE: &str = "aventurine.passive";
const HOLD: &str = "aventurine.hold_skill";

#[derive(Clone, Copy)]
pub(crate) struct Rules {
    pub(crate) back: bool,
    pub(crate) shield_ratio: f64,
    pub(crate) shield_flat: f64,
    pub(crate) cap: f64,
    pub(crate) opening_factor: f64,
    pub(crate) ultimate: f64,
    pub(crate) crit_taken: f64,
    pub(crate) follow: f64,
    pub(crate) eff_res: f64,
    pub(crate) follow_shield_ratio: f64,
    pub(crate) follow_shield_flat: f64,
    pub(crate) hit_points: f64,
    pub(crate) ally_points: f64,
    pub(crate) skill_energy: f64,
    pub(crate) ult_energy: f64,
    pub(crate) follow_energy: f64,
}
impl Rules {
    pub(crate) fn new(b: &CharacterBuild) -> Self {
        let e5 = 2 * u8::from(b.eidolons >= 5);
        let s = usize::from(b.levels.skill + e5 - 1);
        let u = usize::from(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3) - 1);
        let t = usize::from(b.levels.talent + e5 - 1);
        let crit_taken = [
            0.09, 0.096, 0.102, 0.108, 0.114, 0.12, 0.1275, 0.135, 0.1425, 0.15, 0.156, 0.162,
        ][u];
        let eff_res = [
            0.25, 0.275, 0.3, 0.325, 0.35, 0.375, 0.40625, 0.4375, 0.46875, 0.5, 0.525, 0.55,
        ][t];
        Self {
            back: false,
            shield_ratio: [
                0.16, 0.17, 0.18, 0.19, 0.2, 0.208, 0.216, 0.224, 0.232, 0.24, 0.248, 0.256,
            ][s],
            shield_flat: [
                80., 128., 164., 200., 224., 248., 266., 284., 302., 320., 338., 356.,
            ][s],
            cap: 2.,
            opening_factor: 1.,
            ultimate: 18. * crit_taken,
            crit_taken,
            follow: eff_res * 0.5,
            eff_res,
            follow_shield_ratio: 0.072,
            follow_shield_flat: 96.,
            hit_points: 1.,
            ally_points: 1.,
            skill_energy: 30.,
            ult_energy: 5.,
            follow_energy: 1.,
        }
    }
    fn group(self, effects: Vec<Effect>) -> Effect {
        Effect::WithTargets {
            selection: TargetSelection {
                area: if self.back {
                    TargetArea::Row(BattleRow::Front)
                } else {
                    TargetArea::All
                },
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects,
        }
    }
    fn shield(self, small: bool, target: Target, factor: f64) -> Effect {
        let base = |ratio, flat| add(mul(attr(Attribute::Defense), n(ratio)), n(flat));
        let full = base(self.shield_ratio, self.shield_flat);
        Effect::LayeredShield {
            key: SHIELD,
            mode: ShieldMode::Stack,
            amount: if small {
                base(self.follow_shield_ratio, self.follow_shield_flat)
            } else {
                mul(full.clone(), n(factor))
            },
            max_total: mul(
                mul(full, n(self.cap)),
                add(n(1.), attr(Attribute::ShieldBonus)),
            ),
            duration_turns: 3,
            target,
        }
    }
    fn team_shield(self, small: bool, factor: f64) -> Effect {
        if self.back {
            self.group(vec![self.shield(small, ContextTarget, factor)])
        } else {
            self.shield(small, AllAllies, factor)
        }
    }
}
fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn attr(stat: Attribute) -> Expr {
    Expr::Attribute {
        stat,
        read: Read::Total,
    }
}
fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}
fn mul(left: Expr, right: Expr) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: right.into(),
    }
}
fn cap(left: Expr, max: f64) -> Expr {
    Expr::Minimum {
        left: left.into(),
        right: n(max).into(),
    }
}
fn var(key: &str) -> Expr {
    Expr::VariableOrDefault {
        key: key.into(),
        default: 0.,
    }
}
fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}
fn cond(key: &str, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left: var(key),
        comparison,
        right: n(value),
    }
}
fn when(conditions: Vec<Condition>, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::All { conditions },
        then_effects,
        else_effects: vec![],
    }
}
fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target,
    }
}
fn remove(id: &str) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target: SelfUnit,
        from_any_source: false,
    }
}
fn listen(
    m: &mut Mechanics,
    b: &CharacterBuild,
    event: BattleEvent,
    own: bool,
    effects: Vec<Effect>,
) {
    m.triggers.push(Trigger {
        owner: b.owner.clone(),
        event,
        subject: own.then(|| b.owner.clone()),
        action: None,
        uses: 0,
        duration: 0,
        expires_on: None,
        effects,
    });
}
fn ready() -> Effect {
    when(
        vec![
            cond(POINTS, Comparison::GreaterEqual, 7.),
            Condition::HasSelectableEnemy,
            Condition::CanFollowUp,
        ],
        vec![Effect::RequestUniqueFollowUp {
            action: FOLLOW.into(),
            inherit_primary: false,
        }],
    )
}
pub(crate) fn gain(amount: Expr) -> Vec<Effect> {
    vec![set(POINTS, cap(add(var(POINTS), amount), 10.)), ready()]
}
fn hit(
    b: &CharacterBuild,
    target: Target,
    ratio: f64,
    attack_type: AttackType,
    toughness: f64,
) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::Defense,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Imaginary,
        },
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = b.break_damage {
        effects.push(Effect::ElementalToughness {
            amount: toughness,
            element: Element::Imaginary,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}
fn basic(b: &CharacterBuild) -> Action {
    let level = b.levels.basic + u8::from(b.eidolons >= 3);
    let mut effects = vec![];
    if b.eidolons >= 2 {
        effects.push(apply(RES, AbilityTarget));
    }
    effects.extend(hit(
        b,
        AbilityTarget,
        0.1 * f64::from(4 + level),
        AttackType::Direct,
        10.,
    ));
    Action {
        id: "aventurine.basic".into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 1,
        energy_cost: 0.,
        energy_gain: 20.,
        effects,
    }
}
fn ultimate(b: &CharacterBuild, r: Rules) -> Action {
    let mut effects = vec![Effect::RandomInteger {
        key: COIN.into(),
        min: 1,
        max: 7,
    }];
    effects.extend(gain(var(COIN)));
    effects.push(apply(CRIT, AbilityTarget));
    effects.extend(hit(b, AbilityTarget, r.ultimate, AttackType::Ultimate, 30.));
    if b.eidolons >= 1 {
        effects.push(Effect::AttackFinish);
        effects.push(r.team_shield(false, 1.));
    }
    Action {
        id: ULT.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 110.,
        energy_gain: r.ult_energy,
        effects,
    }
}
fn follow(b: &CharacterBuild, r: Rules) -> Action {
    let mut effects = vec![set(POINTS, add(var(POINTS), n(-7.)))];
    let e4 = b.eidolons >= 4;
    if e4 {
        effects.push(apply(DEF, SelfUnit));
    }
    let mut segment = hit(b, ContextTarget, r.follow, AttackType::Insert, 10. / 3.);
    if !r.back {
        segment.push(Effect::RegenerateEnergy {
            amount: n(r.follow_energy),
            target: SelfUnit,
        });
    }
    effects.push(Effect::DynamicBounce {
        hits: n(if e4 { 10. } else { 7. }),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: segment,
    });
    if b.traces.b3 || r.back {
        effects.push(Effect::AttackFinish);
        // 先按补盾前的盾量选人，避免全体补盾到上限后改变平局。
        effects.push(Effect::WithTargets {
            selection: TargetSelection {
                area: if r.back {
                    TargetArea::Row(BattleRow::Front)
                } else {
                    TargetArea::All
                },
                order: TargetOrder::LowestShield,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![r.team_shield(true, 1.), r.shield(true, ContextTarget, 1.)],
        });
    }
    Action {
        id: FOLLOW.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: if r.back { r.follow_energy } else { 0. },
        effects,
    }
}

fn define(
    m: &mut Mechanics,
    id: &str,
    properties: Vec<PropertyChange>,
    ticks: u32,
    status: Option<StatusRule>,
) -> Result<(), String> {
    m.register_modifier(
        id,
        ModifierDefinition {
            properties,
            max_stacks: 1,
            stack_mode: StackMode::ReplaceBySource,
            burn_ratio: None,
            lifetime: (ticks > 0).then_some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks,
            }),
        },
        status,
    )
    .map_err(|id| format!("conflicting Aventurine modifier {id}"))
}
fn prop(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}
fn debuff(m: &mut Mechanics, id: &str, change: PropertyChange) -> Result<(), String> {
    define(
        m,
        id,
        vec![change],
        3,
        Some(StatusRule {
            kind: StatusKind::Debuff,
            dispellable: true,
            chance: None,
        }),
    )
}

fn passives(
    m: &mut Mechanics,
    b: &CharacterBuild,
    r: Rules,
    opening: &mut Vec<Effect>,
) -> Result<(), String> {
    debuff(m, CRIT, prop(Property::CritDamageTaken, r.crit_taken))?;
    if b.eidolons >= 2 && !r.back {
        debuff(m, RES, prop(Property::Bonus(Attribute::Resistance), -0.12))?;
    }
    if b.eidolons >= 4 {
        define(
            m,
            DEF,
            vec![prop(Property::DefenseAddedRatio, 0.4)],
            2,
            None,
        )?;
    }
    let mut properties = vec![];
    if b.traces.b1 && !r.back {
        // SkillTree01 先扣除防御转化区，再按完整的百点防御计算。
        let excess = add(
            Expr::Attribute {
                stat: Attribute::Defense,
                read: Read::Basic,
            },
            n(-1600.),
        );
        let steps = Expr::Floor {
            value: mul(
                Expr::Maximum {
                    left: n(0.).into(),
                    right: excess.into(),
                },
                n(0.01),
            )
            .into(),
        };
        properties.push(PropertyChange {
            property: Property::conversion(Attribute::CritRate),
            value: cap(mul(steps, n(0.02)), 0.48),
        });
    }
    if b.eidolons >= 6 {
        properties.push(PropertyChange {
            property: Property::conversion(Attribute::DamageBonus),
            value: cap(
                mul(
                    Expr::ShieldedAllyCount {
                        exclude_self: !r.back,
                        front_only: r.back,
                    },
                    n(0.5),
                ),
                1.5,
            ),
        });
    }
    if !properties.is_empty() {
        define(m, PASSIVE, properties, 0, None)?;
        opening.push(apply(PASSIVE, SelfUnit));
        listen(
            m,
            b,
            BattleEvent::Revive,
            true,
            vec![apply(PASSIVE, SelfUnit)],
        );
    }
    m.shield_bonuses.entry(b.owner.clone()).or_default().insert(
        SHIELD,
        ShieldBonuses {
            effect_res: r.eff_res,
            crit_damage: if b.eidolons >= 1 { 0.2 } else { 0. },
            control_cooldown: 2,
            self_only_control: !r.back,
        },
    );
    Ok(())
}

fn talent(m: &mut Mechanics, b: &CharacterBuild, r: Rules) {
    let mut conditions = vec![
        Condition::EventTargetInTeam,
        Condition::AttackedWithShield { key: SHIELD },
    ];
    if r.back {
        conditions.push(Condition::EventTargetOnRow {
            row: BattleRow::Front,
        });
    }
    let received = if r.back {
        gain(n(r.hit_points))
    } else {
        vec![Effect::Conditional {
            condition: Condition::EventFlag {
                flag: EventFlag::TargetIsSelf,
            },
            then_effects: gain(n(r.hit_points + 1.)),
            else_effects: gain(n(r.hit_points)),
        }]
    };
    listen(
        m,
        b,
        BattleEvent::UnitAttacked,
        false,
        vec![when(conditions, received)],
    );
    if b.traces.b3 || r.back {
        // 每次追击只计一次，按实际命中类型识别转为追加攻击的其他招式。
        let mut checks = vec![
            Condition::EventSourceIsTeammate,
            Condition::Any {
                conditions: vec![
                    Condition::HitAttackType {
                        attack_type: AttackType::Insert,
                    },
                    Condition::ActionKind {
                        kind: ActionKind::FollowUp,
                    },
                ],
            },
            Condition::HasShield {
                key: SHIELD,
                target: EventSource,
            },
            cond(ALLY_COUNT, Comparison::Less, 3.),
        ];
        if r.back {
            checks.push(Condition::EventSourceOnRow {
                row: BattleRow::Front,
                roster_only: false,
            });
        }
        listen(
            m,
            b,
            BattleEvent::TurnStart,
            true,
            vec![set(ALLY_COUNT, n(0.))],
        );
        listen(
            m,
            b,
            BattleEvent::AttackStart,
            false,
            vec![set(INSERT, n(0.))],
        );
        listen(
            m,
            b,
            BattleEvent::Hit,
            false,
            vec![when(checks, vec![set(INSERT, n(1.))])],
        );
        let mut add_point = vec![
            set(INSERT, n(0.)),
            set(ALLY_COUNT, add(var(ALLY_COUNT), n(1.))),
        ];
        add_point.extend(gain(n(r.ally_points)));
        listen(
            m,
            b,
            BattleEvent::AfterAttack,
            false,
            vec![when(
                vec![
                    Condition::EventSourceIsTeammate,
                    cond(INSERT, Comparison::Equal, 1.),
                ],
                add_point,
            )],
        );
    }
    for event in [
        BattleEvent::TurnStart,
        BattleEvent::WaveStart,
        BattleEvent::EnemyReinforced,
        BattleEvent::EnemyPhaseChanged,
        BattleEvent::ActionEnd,
    ] {
        listen(m, b, event, false, vec![ready()]);
    }
}

fn automatic(m: &mut Mechanics, b: &CharacterBuild, r: Rules) -> Result<(), String> {
    if r.back {
        m.automatic_allies.insert(b.owner.clone());
        return Ok(());
    }
    define(m, HOLD, vec![], 0, None)?;
    m.auto_skip_with_modifier
        .entry(b.owner.clone())
        .or_default()
        .insert(SKILL.into(), HOLD.into());
    listen(
        m,
        b,
        BattleEvent::TurnStart,
        true,
        vec![
            apply(HOLD, SelfUnit),
            r.group(vec![when(
                vec![Condition::Not {
                    condition: Condition::HasShield {
                        key: SHIELD,
                        target: ContextTarget,
                    }
                    .into(),
                }],
                vec![remove(HOLD)],
            )]),
        ],
    );
    listen(m, b, BattleEvent::TurnEnd, true, vec![remove(HOLD)]);
    Ok(())
}
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    b: &CharacterBuild,
) -> Result<(), String> {
    install_with_rules(scene, index, b, Rules::new(b))
}
pub(crate) fn install_with_rules(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    b: &CharacterBuild,
    r: Rules,
) -> Result<(), String> {
    let m = &mut *scene.mechanics;
    if b.eidolons >= 4 || b.technique && !r.back {
        for unit in scene.allies.iter() {
            m.base_defense
                .entry(unit.id.clone())
                .or_insert(unit.stats.defense);
        }
    }
    let mut opening = vec![set(POINTS, n(0.))];
    passives(m, b, r, &mut opening)?;
    if b.technique && !r.back {
        technique(m, &mut opening, b.technique_uses.max(1))?;
    }
    if b.traces.b2 || r.back {
        opening.push(r.team_shield(false, r.opening_factor));
    }
    listen(m, b, BattleEvent::BattleStart, false, opening);
    talent(m, b, r);
    automatic(m, b, r)?;
    m.strong_enemy_targets
        .entry(b.owner.clone())
        .or_default()
        .insert(ULT.into(), CRIT.into());
    let mut actions = vec![Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: if r.back { 0 } else { 1 },
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: r.skill_energy,
        effects: vec![r.team_shield(false, 1.)],
    }];
    if !r.back {
        actions.push(basic(b));
    }
    actions.extend([ultimate(b, r), follow(b, r)]);
    scene.allies[index].actions = actions;
    Ok(())
}

fn technique(m: &mut Mechanics, opening: &mut Vec<Effect>, uses: u8) -> Result<(), String> {
    const ROLL: &str = "aventurine.technique_roll";
    const R: &str = "aventurine.technique_r";
    const SR: &str = "aventurine.technique_sr";
    const SSR: &str = "aventurine.technique_ssr";
    for (id, ratio) in [(R, 0.24), (SR, 0.36), (SSR, 0.6)] {
        define(
            m,
            id,
            vec![prop(Property::DefenseAddedRatio, ratio)],
            3,
            None,
        )?;
    }
    // LocalPlayer_Aventurine_00_Ability 的权重和 _no_ssr_times 阈值均来自
    // 未赋值的动态参数。三档暂按 2:3:1 抽取，保底阈值待核对。
    const DRAW: &str = "aventurine.technique_draw";
    opening.push(set(ROLL, n(0.)));
    opening.push(Effect::Repeat {
        count: n(f64::from(uses)),
        effects: vec![
            Effect::RandomInteger {
                key: DRAW.into(),
                min: 1,
                max: 6,
            },
            set(
                ROLL,
                Expr::Maximum {
                    left: var(ROLL).into(),
                    right: var(DRAW).into(),
                },
            ),
        ],
    });
    // 全队共享最高结果，重复使用只刷新候选档位，最终统一施加一次。
    opening.push(Effect::Conditional {
        condition: cond(ROLL, Comparison::LessEqual, 2.),
        then_effects: vec![apply(R, AllAllies)],
        else_effects: vec![Effect::Conditional {
            condition: cond(ROLL, Comparison::LessEqual, 5.),
            then_effects: vec![apply(SR, AllAllies)],
            else_effects: vec![apply(SSR, AllAllies)],
        }],
    });
    Ok(())
}
