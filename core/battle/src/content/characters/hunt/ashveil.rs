//! 本体 1504。4.8.0 TurnBasedGameData@1d1c113d0 的 AvatarSkillConfig、AvatarRankConfig、
//! AvatarSkillTreeConfig 和 Avatar_Ashveil_00_Ability。技能等级由组装入口校验。
use crate::{
    content::characters::{attack_hit, n, set, skill_growth_steps, var},
    content::prelude::*,
    dynamic_scope::DynamicScope,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use std::collections::BTreeMap;

use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

/// 本体与后台共用动作和饲饵。持久变量只登记充能与婪酣，其他计数随施放结束清除。
pub(crate) const SKILL: ActionKey = ActionKey::new("ashveil.skill");
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("ashveil.ultimate");
pub(crate) const FOLLOW_UP: ActionKey = ActionKey::new("ashveil.follow_up");
pub(crate) const ENHANCED_FOLLOW_UP: ActionKey = ActionKey::new("ashveil.enhanced_follow_up");
pub(crate) const BAIT: ModifierKey = ModifierKey::new("ashveil.bait");
pub(crate) const CHARGE: VariableKey = VariableKey::new(0, "ashveil.charge");
pub(crate) const GLUTTONY: VariableKey = VariableKey::new(1, "ashveil.gluttony");
const WAS_BAIT: VariableKey = VariableKey::new(4, "was_bait");
const SPENT: VariableKey = VariableKey::new(2, "ashveil.spent");
pub(crate) const FOLLOW_BONUS: ModifierKey = ModifierKey::new("ashveil.follow_bonus");
const DEFENSE: ModifierKey = ModifierKey::new("ashveil.defense");
const TEAM: ModifierKey = ModifierKey::new("ashveil.team");
const INSERT_CRIT: ModifierKey = ModifierKey::new("ashveil.insert_crit");
const ATTACK: ModifierKey = ModifierKey::new("ashveil.e4");
const EARNED: ModifierKey = ModifierKey::new("ashveil.e6");
const BASIC: ActionKey = ActionKey::new("ashveil.basic");
const INSERT: ModifierKey = ModifierKey::new("ashveil.in_follow");
const USED: VariableKey = VariableKey::new(3, "ashveil.round_used");
const PENDING: ModifierKey = ModifierKey::new("ashveil.pending");
pub(crate) const ENHANCED_PENDING: ModifierKey = ModifierKey::new("ashveil.enhanced_pending");

/// 本体和后台按各自的等级、星级与行迹配置共用技能流程。
pub(crate) struct Rules<'a> {
    pub input: &'a CharacterBuild,
    pub cap: u8,
    pub gain_on_cast: bool,
    /// 追击增伤的基础值和每层加成。未解锁时，获得和消耗婪酣都跳过刷新。
    pub follow_bonus: Option<(f64, f64)>,
    pub insert_crit: Option<f64>,
}

/// 战技和天赋从一倍起算，终结技在同一成长曲线上取两倍。
fn growth(level: u8) -> f64 {
    1. + 0.1 * skill_growth_steps(level)
}

fn scoped(key: VariableKey) -> Expr {
    Expr::ScopedVariable {
        scope: DynamicScope::Ability,
        key: key.into(),
    }
}

fn record(key: VariableKey, value: Expr) -> Effect {
    Effect::SetScopedDynamicValue {
        scope: DynamicScope::Ability,
        key: key.into(),
        value,
    }
}

/// 隔离每次施放的旧饵命中标志、当前轮次和二魂累计消耗。
pub(crate) fn scope(effects: Vec<Effect>) -> Vec<Effect> {
    vec![Effect::WithDynamicScope {
        scope: DynamicScope::Ability,
        effects,
    }]
}

fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}

/// 仅撤销本人施加的饲饵，再将新饵附到本次指定的目标上。
fn transfer() -> [Effect; 2] {
    [
        remove(BAIT, Target::EnemyAuraRecipients),
        apply(BAIT, AbilityTarget),
    ]
}

fn add(a: Expr, b: Expr) -> Expr {
    Expr::Add {
        left: Box::new(a),
        right: Box::new(b),
    }
}

pub(crate) fn times(a: Expr, b: f64) -> Expr {
    Expr::Multiply {
        left: Box::new(a),
        right: Box::new(n(b)),
    }
}

fn has(id: ModifierKey, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}

fn enough(left: Expr, amount: f64) -> Condition {
    Condition::Compare {
        left,
        comparison: Comparison::GreaterEqual,
        right: n(amount),
    }
}

pub(crate) fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

pub(crate) fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

pub(crate) fn remove(id: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}

pub(crate) fn bonus(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

pub(crate) fn status(properties: Vec<PropertyChange>) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        lifetime: None,
    }
}

/// 立即申请追击，同一动作等待期间合并请求。饲饵暂不可选或本人受控时保留标记，
/// 由持续监听在可出手后重试，避免把本次追击转给没有饲饵的敌人。
fn follow(id: ActionKey, pending: ModifierKey) -> Vec<Effect> {
    vec![
        apply(pending, SelfUnit),
        Effect::RequestUniqueFollowUp {
            action: id.into(),
            inherit_primary: false,
        },
    ]
}

/// 创建零收支动作，普攻、战技和终结技在各自入口补充费用与收益。
pub(crate) fn action(id: ActionKey, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        effects,
        energy_cost: 0.,
        energy_gain: 0.,
        sp_cost: 0,
        sp_gain: 0,
    }
}

pub(crate) fn repeat(count: u32, effects: Vec<Effect>) -> Effect {
    Effect::Repeat {
        count: n(f64::from(count)),
        effects,
    }
}

/// 按施放者回能效率恢复能量。队友命中饲饵的固定回能另行结算。
pub(crate) fn energy(amount: f64) -> Effect {
    Effect::RegenerateEnergy {
        amount: n(amount),
        target: SelfUnit,
    }
}

/// 暂不可选的敌人仍持有饲饵。等待转阶段的原目标也保留唯一标记。
fn bait_present() -> Condition {
    Condition::Any {
        conditions: vec![
            has(BAIT, Target::EnemyAuraRecipients),
            Condition::PhasingEnemyHasModifier { id: BAIT.into() },
        ],
    }
}

/// 饲饵仍在时保留原目标。补位敌人也立即受到全场减防。
pub(crate) fn mark() -> Vec<Effect> {
    vec![
        when(
            Condition::Not {
                condition: Box::new(bait_present()),
            },
            vec![Effect::WithTargets {
                selection: TargetSelection {
                    order: TargetOrder::LowestHp,
                    count: Some(1),
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: vec![apply(BAIT, ContextTarget)],
            }],
        ),
        apply(DEFENSE, Target::EnemyAuraRecipients),
    ]
}

/// 强化追击开始时清空本次的婪酣消耗记录。
pub(crate) fn reset_spent() -> Effect {
    record(SPENT, n(0.))
}

/// 每完成一次扣款便记录四层，供二魂在收尾时计算返还。
pub(crate) fn record_spent() -> Effect {
    record(SPENT, add(scoped(SPENT), n(4.)))
}

/// 每轮重新检查可用婪酣，计入前一轮击杀时获得的层数。
pub(crate) fn can_spend() -> Condition {
    enough(var(GLUTTONY.name()), 4.)
}

/// 在追加命中前扣除四层婪酣，调用方随后刷新追击增伤。
pub(crate) fn spend_four() -> Effect {
    set(GLUTTONY.name(), add(var(GLUTTONY.name()), n(-4.)))
}

impl Rules<'_> {
    /// 构造一次雷属性命中。追加伤害的削韧值为零时不发起击破结算。
    pub(crate) fn hit(
        &self,
        ratio: f64,
        stance: f64,
        attack_type: AttackType,
        target: Target,
    ) -> Vec<Effect> {
        attack_hit(
            Element::Thunder,
            target,
            attack_type,
            n(ratio),
            stance,
            self.input.break_damage.filter(|_| stance > 0.),
        )
    }

    /// 上限只限制现有层数。六魂按每次获得量累计，消耗时保留。
    pub(crate) fn gain(&self, amount: f64) -> Vec<Effect> {
        self.gain_layers(n(amount))
    }

    fn gain_layers(&self, amount: Expr) -> Vec<Effect> {
        let mut effects = vec![set(
            GLUTTONY.name(),
            Expr::Minimum {
                left: Box::new(add(var(GLUTTONY.name()), amount.clone())),
                right: Box::new(n(f64::from(self.cap))),
            },
        )];
        if self.follow_bonus.is_some() {
            effects.push(apply(FOLLOW_BONUS, SelfUnit));
        }
        if self.input.eidolons >= 6 {
            effects.push(Effect::AddModifier {
                id: EARNED.into(),
                target: SelfUnit,
                stacks: amount,
            });
        }
        effects
    }

    /// 二魂按本次强化追击的累计消耗统一取整，返还也计入六魂。
    pub(crate) fn refund(&self) -> Effect {
        when(
            enough(scoped(SPENT), 4.),
            self.gain_layers(Expr::Floor {
                value: Box::new(times(scoped(SPENT), 0.35)),
            }),
        )
    }

    /// 先记录原有饲饵，再转移标记。旧饵触发附伤，实际消耗战技点时再返还。
    pub(crate) fn skill(&self, main: f64, extra: f64, sp_cost: u8) -> Action {
        // 在转移前记录旧饲饵。第一段后回能，第二段后才判定附伤与返还。
        let mut new_bait = vec![record(WAS_BAIT, n(0.))];
        new_bait.extend(transfer());
        let mut effects = vec![Effect::Conditional {
            condition: has(BAIT, AbilityTarget),
            then_effects: vec![record(WAS_BAIT, n(1.))],
            else_effects: new_bait,
        }];
        if self.gain_on_cast {
            effects.extend(self.gain(1.));
        }
        effects.extend(self.hit(main * 0.6, 12., AttackType::Direct, AbilityTarget));
        effects.push(energy(30.));
        effects.extend(self.hit(main * 0.4, 8., AttackType::Direct, AbilityTarget));
        let mut bonus_hit = self.hit(extra, 0., AttackType::Direct, AbilityTarget);
        if sp_cost > 0 {
            bonus_hit.push(Effect::SkillPoints {
                amount: n(f64::from(sp_cost)),
            });
        }
        effects.push(when(enough(scoped(WAS_BAIT), 1.), bonus_hit));
        Action {
            sp_cost,
            ..action(SKILL, ActionKind::Skill, scope(effects))
        }
    }

    /// 终结技分二十段，结算后请求一次免费强化追击并补满充能。
    pub(crate) fn ultimate(
        &self,
        mut effects: Vec<Effect>,
        cost: f64,
        ratio: f64,
        stance: f64,
        target: Target,
    ) -> Action {
        if self.gain_on_cast {
            effects.extend(self.gain(2.));
        }
        if self.input.eidolons >= 4 {
            effects.push(apply(ATTACK, SelfUnit));
        }
        effects.push(repeat(
            20,
            self.hit(ratio / 20., stance, AttackType::Ultimate, target),
        ));
        effects.push(when(
            bait_present(),
            follow(ENHANCED_FOLLOW_UP, ENHANCED_PENDING),
        ));
        effects.push(set(CHARGE.name(), n(3.)));
        Action {
            energy_cost: cost,
            ..action(ULTIMATE, ActionKind::Ultimate, effects)
        }
    }

    /// 普通追击和本体强化追击的起手均为十段。仅普通追击扣费，首段后回能。
    pub(crate) fn follow_hits(
        &self,
        ratio: f64,
        energy_gain: f64,
        spend_charge: bool,
    ) -> Vec<Effect> {
        let pending = if spend_charge {
            PENDING
        } else {
            ENHANCED_PENDING
        };
        let mut effects = vec![remove(pending, SelfUnit)];
        if spend_charge {
            effects.push(set(CHARGE.name(), add(var(CHARGE.name()), n(-1.))));
        }
        let hit = self.hit(ratio / 10., 0.5, AttackType::Insert, AbilityTarget);
        effects.extend(hit.clone());
        effects.extend([energy(energy_gain), repeat(9, hit)]);
        effects
    }

    /// 登记饲饵、全场减防和星魂效果。每次婪酣变化时重新计算追击增伤。
    pub(crate) fn modifiers(&self, reduction: f64) -> BTreeMap<ModifierKey, ModifierDefinition> {
        let eid = self.input.eidolons;
        let mut modifiers = BTreeMap::new();
        modifiers.insert(BAIT, status(vec![]));
        modifiers.insert(PENDING, status(vec![]));
        modifiers.insert(ENHANCED_PENDING, status(vec![]));
        let mut defense = vec![bonus(Property::DefenseReductionTaken, reduction)];
        if eid >= 1 {
            defense.extend([
                bonus(Property::Vulnerability, 0.24),
                bonus(Property::VulnerabilityBelowHalf, 0.12),
            ]);
        }
        if eid >= 6 {
            defense.push(bonus(Property::Bonus(Attribute::Resistance), -0.2));
            modifiers.insert(
                EARNED,
                ModifierDefinition {
                    stack_mode: StackMode::AddBySource,
                    max_stacks: 30,
                    ..status(vec![bonus(Property::DamageBonus, 0.04)])
                },
            );
        }
        modifiers.insert(DEFENSE, status(defense));
        if eid >= 4 {
            modifiers.insert(
                ATTACK,
                ModifierDefinition {
                    lifetime: Some(Lifetime {
                        event: BattleEvent::TurnEnd,
                        unit: TickUnit::Owner,
                        ticks: 3,
                    }),
                    ..status(vec![bonus(Property::AttackAddedRatio, 0.4)])
                },
            );
        }
        if let Some((base, per_layer)) = self.follow_bonus {
            modifiers.insert(
                FOLLOW_BONUS,
                status(vec![PropertyChange {
                    property: Property::InsertDamageBonus,
                    value: add(n(base), times(var(GLUTTONY.name()), per_layer)),
                }]),
            );
        }
        if let Some(crit) = self.insert_crit {
            modifiers.insert(TEAM, status(vec![bonus(Property::CritDamage, 0.4)]));
            modifiers.insert(
                INSERT_CRIT,
                status(vec![bonus(Property::InsertCritDamage, crit)]),
            );
        }
        modifiers
    }

    /// 光环包含暂不可选的队友。忆灵从主人继承面板暴伤，只直接施加追击暴伤。
    fn aura(change: fn(ModifierKey, Target) -> Effect) -> Effect {
        Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AllIncludingUnselectable,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![
                change(INSERT_CRIT, ContextTarget),
                when(
                    Condition::ContextTargetIsCharacter,
                    vec![change(TEAM, ContextTarget)],
                ),
            ],
        }
    }

    /// 入场与本人复活共用追击增伤及全队暴伤光环。
    pub(crate) fn opening(&self) -> Vec<Effect> {
        let mut opening = vec![];
        if self.follow_bonus.is_some() {
            opening.push(apply(FOLLOW_BONUS, SelfUnit));
        }
        if self.insert_crit.is_some() {
            opening.push(Self::aura(apply));
        }
        opening
    }

    /// 本人倒下时撤销仍在场的饲饵、减防和队伍暴伤。
    pub(crate) fn cleanup(&self) -> Vec<Effect> {
        let mut cleanup = vec![
            remove(BAIT, Target::EnemyAuraRecipients),
            remove(DEFENSE, Target::EnemyAuraRecipients),
        ];
        if self.insert_crit.is_some() {
            cleanup.push(Self::aura(remove));
        }
        cleanup
    }

    pub(crate) fn trigger(
        &self,
        event: BattleEvent,
        subject: Option<&str>,
        effects: Vec<Effect>,
    ) -> Trigger {
        Trigger {
            owner: String::new(),
            event,
            subject: subject.map(str::to_owned),
            action: None,
            uses: 0,
            expires_on: None,
            duration: 0,
            effects,
        }
    }

    /// 给中途入场的忆灵和复活后清除了状态的角色补回暴伤。
    pub(crate) fn aura_triggers(&self) -> [Trigger; 2] {
        let sprite = self.trigger(
            BattleEvent::MemospriteEnter,
            None,
            vec![apply(INSERT_CRIT, Target::EventTarget)],
        );
        let revive = self.trigger(
            BattleEvent::Revive,
            None,
            vec![when(
                all(vec![
                    Condition::EventTargetInTeam,
                    Condition::EventTargetIsCharacter,
                ]),
                vec![
                    apply(TEAM, Target::EventTarget),
                    apply(INSERT_CRIT, Target::EventTarget),
                ],
            )],
        );
        [sprite, revive]
    }

    /// 按整次攻击命中的旧标记判定。每次命中饲饵的攻击回能，待执行的同名追击合并。
    pub(crate) fn on_attack(&self, hit_bait: Condition) -> Trigger {
        self.trigger(
            BattleEvent::AttackCompleted,
            None,
            vec![when(
                hit_bait,
                vec![
                    Effect::Energy {
                        amount: 8.,
                        target: SelfUnit,
                    },
                    when(
                        all(vec![enough(var(CHARGE.name()), 1.), bait_present()]),
                        follow(FOLLOW_UP, PENDING),
                    ),
                ],
            )],
        )
    }

    fn basic(&self, ratio: f64) -> Action {
        Action {
            sp_gain: 1,
            energy_gain: 20.,
            ..action(
                BASIC,
                ActionKind::Basic,
                self.hit(ratio, 10., AttackType::Direct, AbilityTarget),
            )
        }
    }

    /// 本体强化追击逐轮锁定当前饲饵，额外命中结束后统一结算婪酣。
    fn insert(&self, talent: f64, ultimate: f64, enhanced: bool) -> Action {
        let mut effects = vec![];
        if self.input.traces.b1 {
            effects.push(apply(INSERT, SelfUnit));
        }
        effects.extend(self.follow_hits(talent, 5., !enhanced));
        if enhanced {
            effects.push(reset_spent());
            let mut consume = vec![record(USED, n(1.)), spend_four(), record_spent()];
            if self.follow_bonus.is_some() {
                consume.push(apply(FOLLOW_BONUS, SelfUnit));
            }
            consume.push(repeat(
                10,
                self.hit(ultimate / 20., 0., AttackType::Insert, ContextTarget),
            ));
            // 每轮锁定一名饲饵，死亡后下一轮才换目标。每轮最多击杀一人补一层。
            effects.push(repeat(
                (u32::from(self.cap) - 1) / 3,
                vec![
                    record(USED, n(0.)),
                    when(
                        can_spend(),
                        vec![Effect::WithTargets {
                            selection: TargetSelection::new(TargetSide::Opposing),
                            effects: vec![when(
                                all(vec![
                                    has(BAIT, ContextTarget),
                                    Condition::Not {
                                        condition: Box::new(enough(scoped(USED), 1.)),
                                    },
                                ]),
                                consume,
                            )],
                        }],
                    ),
                ],
            ));
        }
        effects.push(Effect::AttackFinish);
        if self.input.traces.b1 {
            effects.push(remove(INSERT, SelfUnit));
        }
        effects.extend(self.gain(2.));
        if enhanced && self.input.eidolons >= 2 {
            effects.push(self.refund());
        }
        if enhanced {
            action(ENHANCED_FOLLOW_UP, ActionKind::FollowUp, scope(effects))
        } else {
            action(FOLLOW_UP, ActionKind::FollowUp, effects)
        }
    }
}

/// 绑定观测槽、修饰表和自动选敌标记，拒绝覆盖其他角色或场景已有的同名配置。
pub(crate) fn register_rules(
    scene: &mut CharacterSetup<'_>,
    modifiers: BTreeMap<ModifierKey, ModifierDefinition>,
    charge: f64,
    bait_actions: &[ActionKey],
) -> Result<(), String> {
    if scene.has_ultimate_resource()
        || scene.has_enemy_targets()
        || modifiers
            .keys()
            .any(|id| scene.modifier_id_in_use(id.name()))
        || scene.value(CHARGE.name()).is_some()
        || scene.value(GLUTTONY.name()).is_some()
    {
        return Err(format!("conflicting Ashveil rules for {:?}", scene.owner()));
    }
    for action in bait_actions {
        scene.prefer_enemy(action.name(), BAIT.name());
    }
    for (id, pending) in [(FOLLOW_UP, PENDING), (ENHANCED_FOLLOW_UP, ENHANCED_PENDING)] {
        scene.set_insert_ability_priority(id.name(), InsertAbilityPriority::Attack);
        scene.add_persistent_listener(
            all(vec![has(pending, SelfUnit), has(BAIT, AllEnemies)]),
            PersistentResponse::FollowUp { action: id.into() },
        );
    }
    scene.set_variable(CHARGE, charge)?;
    scene.set_variable(GLUTTONY, 0.)?;
    for (id, definition) in modifiers {
        scene
            .register_modifier(id.name(), definition, None)
            .map_err(|_| format!("conflicting Ashveil rules for {:?}", scene.owner()))?;
    }
    Ok(())
}

/// 组装本体 1504 和货币战争前台共用的常规技能、秘技、行迹和星魂。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    let eid = input.eidolons;
    let e3 = u8::from(eid >= 3);
    let e5 = 2 * u8::from(eid >= 5);
    let basic = 0.4 + 0.1 * f64::from(input.levels.basic + e3);
    let skill = growth(input.levels.skill + e5);
    let ultimate = 2. * growth(input.levels.ultimate + 2 * e3);
    let talent = growth(input.levels.talent + e5);
    let r = Rules {
        input,
        cap: if eid >= 2 { 18 } else { 12 },
        gain_on_cast: input.traces.b1,
        follow_bonus: input.traces.b2.then_some((0.8, 0.1)),
        insert_crit: input.traces.b3.then_some(0.8),
    };
    let owner = scene.owner();
    let mut modifiers = r.modifiers(skill * 0.2);
    if input.traces.b1 {
        modifiers.insert(INSERT, status(vec![]));
    }

    let mut opening = r.opening();
    opening.extend(mark());
    let revive = opening.clone();
    let mut defeated = mark();
    if input.traces.b1 {
        defeated.push(when(has(INSERT, SelfUnit), r.gain(1.)));
    }
    let mut triggers = vec![
        r.trigger(BattleEvent::WaveStart, None, mark()),
        r.trigger(BattleEvent::EnemyReinforced, None, mark()),
        r.trigger(BattleEvent::EnemyPhaseChanged, None, mark()),
        r.trigger(BattleEvent::EnemyDefeated, None, defeated),
        r.on_attack(Condition::TeammateAttackHitModifier { id: BAIT.into() }),
        r.trigger(BattleEvent::Death, Some(owner), r.cleanup()),
        r.trigger(BattleEvent::Revive, Some(owner), revive),
    ];
    if r.insert_crit.is_some() {
        triggers.extend(r.aura_triggers());
    }
    register_rules(
        scene,
        modifiers,
        if input.technique { 3. } else { 2. },
        &[SKILL, ULTIMATE, FOLLOW_UP, ENHANCED_FOLLOW_UP],
    )?;
    // 普攻按生命、强度和雷弱点击破评分。战技和终结技的饲饵加分为 50 × 100，
    // 超过普通单攻的最高分；原饵不可选时再从可选敌人中比较单攻分。
    scene.prefer_common_attack(BASIC, Element::Thunder, [20, 40], false);
    for action in [SKILL, ULTIMATE] {
        scene.prefer_common_attack(action, Element::Thunder, [100, 0], false);
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    if input.technique {
        scene.add_opening(
            priority::EnterBattle::CharacterDamage,
            r.hit(1., 0., AttackType::Maze, AllEnemies),
        );
    }
    scene.add_triggers(triggers);
    scene.set_actions(vec![
        // 自动行动优先对饲饵使用战技，战技点不足时按普攻评分另选目标。
        r.skill(skill, skill * 0.5, 1),
        r.basic(basic),
        Action {
            energy_gain: 5.,
            ..r.ultimate(
                transfer().into(),
                scene.unit().max_energy,
                ultimate,
                1.5,
                AbilityTarget,
            )
        },
        r.insert(talent, ultimate, false),
        r.insert(talent, ultimate, true),
    ]);
    Ok(())
}
