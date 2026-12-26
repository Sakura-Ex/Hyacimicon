//! 4.8.0 1d1c113d0 AvatarSkillConfig 130401–04/07、AvatarSkillTreeConfig、
//! AvatarRankConfig、Avatar_Aventurine_00_Ability。玩法倍率由对应形态提供。
use crate::{
    content::characters::{
        n,
        support::{change as prop, grant as apply},
    },
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllAllies, ContextTarget, EventSource, SelfUnit};
const BASIC: ActionKey = ActionKey::new("aventurine.basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("aventurine.skill");
pub(crate) const ULT: ActionKey = ActionKey::new("aventurine.ultimate");
pub(crate) const FOLLOW: ActionKey = ActionKey::new("aventurine.follow_up");
const FOLLOW_COST: f64 = 7.;
pub(crate) const POINTS: VariableKey = VariableKey::new(0, "aventurine.points");
pub(crate) const SHIELD: u32 = 130402;
const ALLY_COUNT: VariableKey = VariableKey::new(1, "aventurine.ally_count");
const INSERT: VariableKey = VariableKey::new(2, "aventurine.insert");
const COIN: VariableKey = VariableKey::new(3, "aventurine.coin");
const CRIT: ModifierKey = ModifierKey::new("aventurine.unnerved");
const RES: ModifierKey = ModifierKey::new("aventurine.res_down");
const DEF: ModifierKey = ModifierKey::new("aventurine.defense");
const PASSIVE: ModifierKey = ModifierKey::new("aventurine.passive");
const HOLD: ModifierKey = ModifierKey::new("aventurine.hold_skill");

#[derive(Clone, Copy)]
pub(crate) struct Rules {
    pub(crate) shield_row: Option<BattleRow>,
    pub(crate) follow_shield: bool,
    pub(crate) self_hit_bonus: f64,
    pub(crate) self_only_control: bool,
    pub(crate) hit_energy: f64,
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
            shield_row: None,
            follow_shield: b.traces.b3,
            self_hit_bonus: 1.,
            self_only_control: true,
            hit_energy: 1.,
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
            follow_energy: 0.,
        }
    }
    fn shield_area(self) -> TargetArea {
        self.shield_row.map_or(TargetArea::All, TargetArea::Row)
    }
    fn group(self, effects: Vec<Effect>) -> Effect {
        Effect::WithTargets {
            selection: TargetSelection {
                area: self.shield_area(),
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
        if self.shield_row.is_some() {
            self.group(vec![self.shield(small, ContextTarget, factor)])
        } else {
            self.shield(small, AllAllies, factor)
        }
    }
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
fn cond(key: VariableKey, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left: key.read_or(0.),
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
fn remove(id: ModifierKey) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target: SelfUnit,
        from_any_source: false,
    }
}
fn listen(scene: &mut CharacterSetup<'_>, event: BattleEvent, own: bool, effects: Vec<Effect>) {
    let owner = scene.owner();
    scene.add_trigger(Trigger {
        subject: own.then(|| owner.into()),
        ..Trigger::new(owner, event, effects)
    });
}
fn blind_ready() -> Condition {
    cond(POINTS, Comparison::GreaterEqual, FOLLOW_COST)
}

fn ready() -> Effect {
    when(
        vec![
            blind_ready(),
            Condition::HasSelectableEnemy,
            Condition::CanFollowUp,
        ],
        vec![Effect::RequestUniqueFollowUp {
            action: FOLLOW.into(),
            inherit_primary: false,
        }],
    )
}
/// 增加盲注并检查追击申请，实际发动追击时才消耗七点。
pub(crate) fn gain(amount: Expr) -> Vec<Effect> {
    vec![
        POINTS.set(cap(add(POINTS.read_or(0.), amount), 10.)),
        ready(),
    ]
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
        id: BASIC.into(),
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
    effects.extend(gain(COIN.read_or(0.)));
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
    let mut effects = vec![POINTS.set(add(POINTS.read_or(0.), n(-FOLLOW_COST)))];
    let e4 = b.eidolons >= 4;
    if e4 {
        effects.push(apply(DEF, SelfUnit));
    }
    let mut segment = hit(b, ContextTarget, r.follow, AttackType::Insert, 10. / 3.);
    if r.hit_energy > 0. {
        segment.push(Effect::RegenerateEnergy {
            amount: n(r.hit_energy),
            target: SelfUnit,
        });
    }
    effects.push(Effect::DynamicBounce {
        hits: n(if e4 { 10. } else { 7. }),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: segment,
    });
    if r.follow_shield {
        effects.push(Effect::AttackFinish);
        // 先按补盾前的盾量选人，避免全体补盾到上限后改变平局。
        effects.push(Effect::WithTargets {
            selection: TargetSelection {
                area: r.shield_area(),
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
        energy_gain: r.follow_energy,
        effects,
    }
}

fn define(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    ticks: u32,
    status: Option<StatusRule>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                max_stacks: 1,
                stack_mode: StackMode::ReplaceBySource,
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
fn debuff(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    change: PropertyChange,
) -> Result<(), String> {
    define(
        scene,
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
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    r: Rules,
    skills: &Skills,
) -> Result<Vec<Effect>, String> {
    let mut opening = vec![POINTS.set(n(0.))];
    debuff(scene, CRIT, prop(Property::CritDamageTaken, r.crit_taken))?;
    if b.eidolons >= 2 && skills.basic.is_some() {
        debuff(
            scene,
            RES,
            prop(Property::Bonus(Attribute::Resistance), -0.12),
        )?;
    }
    if b.eidolons >= 4 {
        define(
            scene,
            DEF,
            vec![prop(Property::DefenseAddedRatio, 0.4)],
            2,
            None,
        )?;
    }
    let mut properties = vec![];
    if skills.defense_crit {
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
                        exclude_self: r.shield_row.is_none(),
                        front_only: r.shield_row == Some(BattleRow::Front),
                    },
                    n(0.5),
                ),
                1.5,
            ),
        });
    }
    if !properties.is_empty() {
        define(scene, PASSIVE, properties, 0, None)?;
        opening.push(apply(PASSIVE, SelfUnit));
        listen(
            scene,
            BattleEvent::Revive,
            true,
            vec![apply(PASSIVE, SelfUnit)],
        );
    }
    scene.set_shield_bonuses(
        SHIELD,
        ShieldBonuses {
            effect_res: r.eff_res,
            crit_damage: if b.eidolons >= 1 { 0.2 } else { 0. },
            control_cooldown: 2,
            self_only_control: r.self_only_control,
        },
    );
    Ok(opening)
}

fn talent(scene: &mut CharacterSetup<'_>, r: Rules) {
    let mut conditions = vec![
        Condition::EventTargetInTeam,
        Condition::AttackedWithShield { key: SHIELD },
    ];
    if let Some(row) = r.shield_row {
        conditions.push(Condition::EventTargetOnRow { row });
    }
    let received = if r.self_hit_bonus == 0. {
        gain(n(r.hit_points))
    } else {
        vec![Effect::Conditional {
            condition: Condition::EventFlag {
                flag: EventFlag::TargetIsSelf,
            },
            then_effects: gain(n(r.hit_points + r.self_hit_bonus)),
            else_effects: gain(n(r.hit_points)),
        }]
    };
    listen(
        scene,
        BattleEvent::UnitAttacked,
        false,
        vec![when(conditions, received)],
    );
    if r.follow_shield {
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
        if let Some(row) = r.shield_row {
            checks.push(Condition::EventSourceOnRow {
                row,
                roster_only: false,
            });
        }
        listen(
            scene,
            BattleEvent::TurnStart,
            true,
            vec![ALLY_COUNT.set(n(0.))],
        );
        listen(
            scene,
            BattleEvent::AttackStart,
            false,
            vec![INSERT.set(n(0.))],
        );
        listen(
            scene,
            BattleEvent::Hit,
            false,
            vec![when(checks, vec![INSERT.set(n(1.))])],
        );
        let mut add_point = vec![
            INSERT.set(n(0.)),
            ALLY_COUNT.set(add(ALLY_COUNT.read_or(0.), n(1.))),
        ];
        add_point.extend(gain(n(r.ally_points)));
        listen(
            scene,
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
    // 获得盲注和敌人入场时保留原有排队顺序，权限恢复后持续复查余量。
    scene.add_persistent_listener(
        blind_ready(),
        PersistentResponse::FollowUp {
            action: FOLLOW.into(),
        },
    );
    for event in [
        BattleEvent::WaveStart,
        BattleEvent::EnemyReinforced,
        BattleEvent::EnemyPhaseChanged,
    ] {
        listen(scene, event, false, vec![ready()]);
    }
}

fn automatic(scene: &mut CharacterSetup<'_>, r: Rules) -> Result<(), String> {
    define(scene, HOLD, vec![], 0, None)?;
    scene.auto_skip_with_modifier(SKILL.name(), HOLD.name());
    listen(
        scene,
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
    listen(scene, BattleEvent::TurnEnd, true, vec![remove(HOLD)]);
    Ok(())
}
/// 入口决定携带的动作、行迹与开场效果。相同攻击由两个形态共用。
pub(crate) struct Skills {
    pub basic: Option<Action>,
    pub skill_cost: u8,
    pub technique_uses: Option<u8>,
    pub opening_shield: bool,
    pub defense_crit: bool,
}

impl Skills {
    pub(crate) fn new(b: &CharacterBuild) -> Self {
        Self {
            basic: Some(basic(b)),
            skill_cost: 1,
            technique_uses: b.technique.then_some(b.technique_uses.max(1)),
            opening_shield: b.traces.b2,
            defense_crit: b.traces.b1,
        }
    }
}

pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    install_with_rules(
        scene,
        b,
        Rules::new(b),
        Skills::new(b),
        std::convert::identity,
    )
}
pub(crate) fn install_with_rules(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    r: Rules,
    skills: Skills,
    wrap_attack: impl Fn(Action) -> Action,
) -> Result<(), String> {
    // 盲注和终结技点数由本体与玩法形态共用，队友追击只触发砂金本人的计数。
    scene.declare_variable(POINTS)?;
    scene.declare_variable(COIN)?;
    if r.follow_shield {
        scene.declare_variable(ALLY_COUNT)?;
        scene.declare_variable(INSERT)?;
    }
    if b.eidolons >= 4 || skills.technique_uses.is_some() {
        scene.prepare_ally_defenses();
    }
    let mut opening = passives(scene, b, r, &skills)?;
    if let Some(uses) = skills.technique_uses {
        opening.extend(technique(scene, uses)?);
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    // 坚垣筹码在全队开场防御增益生效后取值。
    if skills.opening_shield {
        scene.add_opening(
            priority::EnterBattle::LateBuff,
            vec![r.team_shield(false, r.opening_factor)],
        );
    }
    scene.set_insert_ability_priority(FOLLOW.name(), InsertAbilityPriority::Attack);
    talent(scene, r);
    if skills.basic.is_some() {
        automatic(scene, r)?;
    }
    scene.prefer_strong_enemy(ULT.name(), CRIT.name());
    let mut actions = vec![Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: skills.skill_cost,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: r.skill_energy,
        effects: vec![r.team_shield(false, 1.)],
    }];
    actions.extend(skills.basic);
    actions.extend([wrap_attack(ultimate(b, r)), wrap_attack(follow(b, r))]);
    scene.set_actions(actions);
    Ok(())
}

fn technique(scene: &mut CharacterSetup<'_>, uses: u8) -> Result<[Effect; 3], String> {
    const ROLL: VariableKey = VariableKey::new(4, "aventurine.technique_roll");
    const R: ModifierKey = ModifierKey::new("aventurine.technique_r");
    const SR: ModifierKey = ModifierKey::new("aventurine.technique_sr");
    const SSR: ModifierKey = ModifierKey::new("aventurine.technique_ssr");
    for (id, ratio) in [(R, 0.24), (SR, 0.36), (SSR, 0.6)] {
        define(
            scene,
            id,
            vec![prop(Property::DefenseAddedRatio, ratio)],
            3,
            None,
        )?;
    }
    // LocalPlayer_Aventurine_00_Ability 的权重和 _no_ssr_times 阈值均来自
    // 未赋值的动态参数。三档暂按 2:3:1 抽取，保底阈值待核对。
    const DRAW: VariableKey = VariableKey::new(5, "aventurine.technique_draw");
    scene.declare_variable(ROLL)?;
    scene.declare_variable(DRAW)?;
    let rolls = Effect::Repeat {
        count: n(f64::from(uses)),
        effects: vec![
            Effect::RandomInteger {
                key: DRAW.into(),
                min: 1,
                max: 6,
            },
            ROLL.set(Expr::Maximum {
                left: ROLL.read_or(0.).into(),
                right: DRAW.read_or(0.).into(),
            }),
        ],
    };
    // 全队共享最高结果，重复使用只刷新候选档位，最终统一施加一次。
    let buff = Effect::Conditional {
        condition: cond(ROLL, Comparison::LessEqual, 2.),
        then_effects: vec![apply(R, AllAllies)],
        else_effects: vec![Effect::Conditional {
            condition: cond(ROLL, Comparison::LessEqual, 5.),
            then_effects: vec![apply(SR, AllAllies)],
            else_effects: vec![apply(SSR, AllAllies)],
        }],
    };
    Ok([ROLL.set(n(0.)), rolls, buff])
}
