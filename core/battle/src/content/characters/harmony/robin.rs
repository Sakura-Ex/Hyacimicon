//! 知更鸟（1309）。依据 4.8.0 正式服 1d1c113d0 的 Avatar_Robin_00_Ability、
//! AvatarSkillConfig、AvatarRankConfig、AvatarSkillTreeConfig 和 ComplexSkillAI。
//! 战技随本人自然回合计时。协奏用独立倒计时，期间冻结本人行动条。

mod generated_ai;
use crate::{
    content::characters::{attack_hit, n, skill_growth_steps as growth},
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{ContextTarget, SelfUnit, TeamAuraRecipients};

const BASIC: ActionKey = ActionKey::new("robin.basic");
const SKILL: ActionKey = ActionKey::new("robin.skill");
const ULTIMATE: ActionKey = ActionKey::new("robin.ultimate");
const TALENT: ModifierKey = ModifierKey::new("robin.talent");
const SONG: ModifierKey = ModifierKey::new("robin.song");
const DAMAGE: ModifierKey = ModifierKey::new("robin.damage");
const CONCERTO: ModifierKey = ModifierKey::new("robin.concerto");
const AURA: ModifierKey = ModifierKey::new("robin.concerto.aura");
const ENHANCED: VariableKey = VariableKey::new(0, "robin.enhanced");
pub(crate) const TIME: TimerKey = TimerKey::new("robin.remaining_av");
const SPEED: f64 = 90.;

/// 本体与玩法的一级参数。攻击加成、固定值和附伤各自按终结技等级成长。
pub(crate) struct Tuning {
    /// 战技一级增伤。
    pub(crate) skill: f64,
    /// 协奏一级攻击转化率。
    pub(crate) attack: f64,
    /// 协奏一级固定攻击力。
    pub(crate) flat: f64,
    /// 协奏一级物理附伤倍率。
    pub(crate) ratio: f64,
}

/// 安装本体，玩法替换由前台模块提供参数和额外效果。
pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    install_with(
        scene,
        b,
        Tuning {
            skill: 0.25,
            attack: 0.152,
            flat: 50.,
            ratio: 0.72,
        },
        false,
        vec![],
        vec![],
    )
}

/// 将条件限制在当前事件内，分支中的动作保留攻击目标名单。
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

/// 查询知更鸟自身的计时状态。
fn active(key: ModifierKey) -> Condition {
    Condition::HasModifier {
        id: key.into(),
        target: SelfUnit,
    }
}

/// 同源刷新状态，所有接收者共用施放者的持续时间。
fn grant(key: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: key.into(),
        stacks: n(1.),
        target,
    }
}

/// 清除该知更鸟发出的所有同名增益，包含暂离者。
fn revoke(key: ModifierKey) -> Effect {
    Effect::RevokeModifier { id: key.into() }
}

/// 施放战技和玩法开场共用一次完整的三回合刷新。
fn song() -> Vec<Effect> {
    vec![grant(SONG, SelfUnit), grant(DAMAGE, TeamAuraRecipients)]
}

/// 登记固定属性。实时攻击转化单独读取知更鸟的攻击力基本区。
fn bonus(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

/// 战技计时保存在施放者身上，新入场单位继承剩余期限。
fn statuses(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    tuning: &Tuning,
    ult: f64,
) -> Result<(), String> {
    let skill = growth(b.levels.skill + 2 * u8::from(b.eidolons >= 3));
    let talent = growth(b.levels.talent + 2 * u8::from(b.eidolons >= 5));
    let mut aura = vec![PropertyChange {
        property: Property::Conversion {
            target: Attribute::Attack,
            layer: Layer::Extra,
        },
        value: Expr::Add {
            left: Expr::Multiply {
                left: Expr::Attribute {
                    stat: Attribute::Attack,
                    read: Read::Basic,
                }
                .into(),
                right: n(tuning.attack * (1. + 0.05 * ult)).into(),
            }
            .into(),
            right: n(tuning.flat * (1. + 0.3 * ult)).into(),
        },
    }];
    if b.traces.b2 {
        aura.push(bonus(Property::InsertCritDamage, 0.25));
    }
    if b.eidolons >= 1 {
        aura.push(bonus(
            Property::Bonus(Attribute::ResistancePenetration),
            0.24,
        ));
    }
    if b.eidolons >= 2 {
        scene.ensure_base_speed(102.);
        aura.push(bonus(Property::SpeedAddedRatio, 0.16));
    }
    if b.eidolons >= 4 {
        aura.push(bonus(Property::EffectRes, 0.5));
    }
    let limits = vec![
        bonus(Property::Restrict(Permission::Timeline), 1.),
        bonus(Property::Restrict(Permission::Ultimate), 1.),
        bonus(Property::Immunity(StatusKind::Control), 1.),
    ];
    for (key, properties) in [
        (
            TALENT,
            vec![bonus(Property::CritDamage, 0.05 + 0.015 * talent)],
        ),
        (SONG, vec![]),
        (
            DAMAGE,
            vec![bonus(
                Property::DamageBonus,
                tuning.skill * (1. + 0.1 * skill),
            )],
        ),
        (CONCERTO, limits),
        (AURA, aura),
    ] {
        scene
            .register_modifier(
                key.name(),
                ModifierDefinition {
                    properties,
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: (key == SONG).then_some(Lifetime {
                        event: BattleEvent::TurnStart,
                        unit: TickUnit::Source,
                        ticks: 3,
                    }),
                },
                None,
            )
            .map_err(|id| format!("conflicting Robin modifier {id}"))?;
    }
    Ok(())
}

/// 在这次攻击命中的存活目标中随机选择一人。六魂按实际选中次数消耗八次强化。
fn pursued(ratio: f64, enhanced: bool) -> Effect {
    let hit = |crit_damage| Effect::CriticalAdditionalDamage {
        element: Element::Physical,
        ratio,
        crit_damage,
    };
    let damage = if enhanced {
        Effect::Conditional {
            condition: Condition::Compare {
                left: ENHANCED.read(),
                comparison: Comparison::Greater,
                right: n(0.),
            },
            then_effects: vec![
                ENHANCED.set(Expr::Subtract {
                    left: ENHANCED.read().into(),
                    right: n(1.).into(),
                }),
                hit(6.),
            ],
            else_effects: vec![hit(1.5)],
        }
    } else {
        hit(1.5)
    };
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::AttackTargets,
            order: TargetOrder::Random,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![damage],
    }
}

/// 战技和协奏随施放者撤销，天赋在复活和忆灵入场时重新覆盖全队。
fn listeners(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    ratio: f64,
    counters: &[VariableKey],
    extra: Vec<Effect>,
) {
    let owner = scene.owner();
    let own = |event, effects| Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(owner, event, effects)
    };
    for event in [BattleEvent::Revive, BattleEvent::MemospriteEnter] {
        scene.add_trigger(Trigger::new(
            owner,
            event,
            vec![
                grant(TALENT, TeamAuraRecipients),
                when(active(SONG), vec![grant(DAMAGE, TeamAuraRecipients)]),
                when(active(CONCERTO), vec![grant(AURA, TeamAuraRecipients)]),
            ],
        ));
    }
    scene.add_trigger(own(
        BattleEvent::TurnStart,
        vec![when(
            Condition::Not {
                condition: Box::new(active(SONG)),
            },
            vec![revoke(DAMAGE)],
        )],
    ));
    let mut close = vec![revoke(AURA), revoke(CONCERTO)];
    let mut death = close.clone();
    for &key in counters {
        close.push(key.set(n(0.)));
        // 死亡事件仍绑定原目标，此时存活目标列表已经排除了本人。
        death.push(Effect::SetDynamicValue {
            key: key.into(),
            value: n(0.),
            target: Target::EventTarget,
        });
    }
    death.extend([revoke(TALENT), revoke(SONG), revoke(DAMAGE), timer(0.)]);
    scene.add_trigger(own(BattleEvent::Death, death));
    close.push(Effect::ActImmediately);
    scene.add_trigger(Trigger::on_timer(owner, TIME, close));

    // 天赋每次完整攻击结算一次，二魂额外回能在协奏外也生效。
    let mut attack = vec![
        when(active(CONCERTO), vec![pursued(ratio, b.eidolons >= 6)]),
        Effect::RegenerateEnergy {
            amount: n(if b.eidolons >= 2 { 3. } else { 2. }),
            target: SelfUnit,
        },
    ];
    if !extra.is_empty() {
        attack.push(when(active(CONCERTO), extra));
    }
    scene.add_trigger(Trigger::new(
        owner,
        BattleEvent::AttackCompleted,
        vec![when(Condition::EventSourceInTeam, attack)],
    ));
}

/// 从当前时刻启动协奏倒计时。阵亡时传零取消，避免复活后触发过期的立即行动。
fn timer(av: f64) -> Effect {
    Effect::SetTimer {
        key: TIME.into(),
        speed: SPEED,
        remaining_av: n(av),
    }
}

/// 协奏先将队友行动值归零，四魂再解除控制。本人随独立倒计时结束取得自然回合。
fn ultimate(b: &CharacterBuild) -> Action {
    let mut opening = vec![];
    if b.eidolons >= 6 {
        opening.push(ENHANCED.set(n(8.)));
    }
    opening.extend([grant(CONCERTO, SelfUnit), grant(AURA, TeamAuraRecipients)]);
    opening.push(Effect::WithTargets {
        selection: TargetSelection {
            exclude_self: true,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![Effect::MakeTargetReady {
            target: ContextTarget,
        }],
    });
    if b.eidolons >= 4 {
        opening.push(Effect::Dispel {
            kind: StatusKind::Control,
            count: None,
            target: Target::AllAllies,
        });
    }
    opening.push(timer(10000. / SPEED));
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        energy_cost: 160.,
        energy_gain: 5.,
        sp_cost: 0,
        sp_gain: 0,
        effects: opening,
    }
}

/// 安装共用动作。前台替换可在入场时施加战技、在每轮协奏结束时清零加速层数，
/// 并在每次友方攻击的天赋回能后追加玩法效果。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    tuning: Tuning,
    opening_song: bool,
    mut counters: Vec<VariableKey>,
    on_attack: Vec<Effect>,
) -> Result<(), String> {
    let ult = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3));
    statuses(scene, b, &tuning, ult)?;
    if b.eidolons >= 6 {
        counters.push(ENHANCED);
    }
    for &key in &counters {
        scene.set_variable(key, 0.)?;
    }
    listeners(
        scene,
        b,
        tuning.ratio * (1. + ult / 15.),
        &counters,
        on_attack,
    );
    let mut opening = vec![grant(TALENT, TeamAuraRecipients)];
    if b.traces.b1 {
        opening.push(Effect::Advance {
            fraction: 0.25,
            target: SelfUnit,
        });
    }
    if opening_song {
        opening.extend(song());
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    // 秘技每波回能一次，行迹提前和前台开场战技仅在首波生效。
    if b.technique {
        scene.add_wave_opening(
            priority::EnterBattle::CharacterBuff,
            vec![Effect::RegenerateEnergy {
                amount: n(5.),
                target: SelfUnit,
            }],
        );
    }
    let level = b.levels.basic + u8::from(b.eidolons >= 5);
    // 普攻三段共用一个攻击实例，逐段判暴击和削韧，最后触发一次天赋。
    let mut effects = vec![];
    for share in [0.33, 0.33, 0.34] {
        effects.extend(attack_hit(
            Element::Physical,
            Target::AbilityTarget,
            AttackType::Direct,
            n((0.4 + 0.1 * f64::from(level)) * share),
            10. * share,
            b.break_damage,
        ));
    }
    effects.push(Effect::AttackFinish);
    let basic = Action {
        id: BASIC.into(),
        kind: ActionKind::Basic,
        energy_cost: 0.,
        energy_gain: 20.,
        sp_cost: 0,
        sp_gain: 1,
        effects,
    };
    let skill = Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        energy_cost: 0.,
        energy_gain: if b.traces.b3 { 35. } else { 30. },
        sp_cost: 1,
        sp_gain: 0,
        effects: song(),
    };
    generated_ai::install(scene, BASIC, SKILL);
    scene.register_blast(
        BASIC,
        Element::Physical,
        generated_ai::BASIC_WEIGHTS,
        false,
        SingleAttackScoring::HealthWithBase {
            fixed: generated_ai::BASIC_FIXED,
        },
    );
    scene.auto_skip_with_modifier(SKILL.name(), SONG.name());
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    scene.defer_ultimate_during_team_action();
    scene.set_actions(vec![skill, basic, ultimate(b)]);
    Ok(())
}
