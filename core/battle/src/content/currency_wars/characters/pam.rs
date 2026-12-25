//! 4.8.0 S2 帕姆王（604202）。档案 6042 仅提供面板，战斗使用后台事件 62560。
//!
//! 星级参数取自 `TurnBasedGameData@1d1c113d0` 的 GridFightRoleStar 和
//! GridFightBackBESkillConfig。事件沿用 4.7 目录下的 BattleEvent_GridFight_Origin_100502_00。
use crate::{
    content::characters::{attack_hit, n},
    content::prelude::*,
    elements::Element,
    expression::{Expression as Expr, TargetContextField},
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

/// 开拓意志累计的有效伤害，已乘记录比例。
const RECORD: VariableKey = VariableKey::new(0, "pam.record_damage");
/// 终结技末段量子命中后冻结的真伤总额。
const SNAPSHOT: VariableKey = VariableKey::new(1, "pam.record_damage_snapshot");
/// 真伤出手时的存活敌人数。
const COUNT: VariableKey = VariableKey::new(2, "pam.targets");
/// 植入物给记录比例增加的绝对值。
const BONUS: VariableKey = VariableKey::new(3, "pam.record_ratio_bonus");

const SKILL: ActionKey = ActionKey::new("pam.skill");
const ULTIMATE: ActionKey = ActionKey::new("pam.ultimate");
const SPEED: ModifierKey = ModifierKey::new("pam.speed");
const VULNERABILITY: ModifierKey = ModifierKey::new("pam.vulnerability");

/// 由运营层传入的两件专属植入物，均提高后台强度。
const POWER: u32 = 353201;
const PRIVILEGE: u32 = 353202;

/// 按施加者区分不同星级的修饰定义，保留场景原名。
fn scoped(key: ModifierKey, owner: &str) -> String {
    format!("{}/{owner}", key.name())
}

/// 读取帕姆王本人的记录或结算快照。
fn var(key: VariableKey) -> Expr {
    crate::content::characters::var(key.name())
}

/// 将计算结果写回本人的变量槽。
fn set(key: VariableKey, value: Expr) -> Effect {
    crate::content::characters::set(key.name(), value)
}

/// 按星级拆分每段量子伤害和削韧。战技在攻击结束后挂易伤，终结技在结束前结算真伤。
fn attack(input: &CharacterBuild, i: usize, ultimate: bool, owner: &str) -> Action {
    // Skill02 前五段各 15%，Skill03 前十段各 5%，末段补足倍率和削韧。
    let (ratio, stance, kind, repeats, part, last) = if ultimate {
        (
            [16., 20., 160.][i],
            30.,
            AttackType::Ultimate,
            10.,
            0.05,
            0.5,
        )
    } else {
        ([8., 10., 80.][i], 20., AttackType::Direct, 5., 0.15, 0.25)
    };
    let hit = |share: f64| {
        attack_hit(
            Element::Quantum,
            Target::AllEnemies,
            kind,
            n(ratio * share),
            stance * share,
            input.break_damage,
        )
    };
    let mut effects = vec![Effect::Repeat {
        count: n(repeats),
        effects: hit(part),
    }];
    effects.extend(hit(last));
    if ultimate {
        // EqualSplitInTargets 在末段之后重新选人。目标序号从 1 开始，最后一个即人数。
        // 全灭时人数保留 0，真伤表达式在选人前求值，故除数至少为 1。
        effects.extend([
            set(SNAPSHOT, var(RECORD)),
            set(COUNT, n(0.)),
            Effect::WithEnemyTargets {
                selection: EnemyTargetSelection::All,
                effects: vec![set(
                    COUNT,
                    Expr::TargetContext {
                        field: TargetContextField::TargetIndex,
                    },
                )],
            },
            Effect::TrueDamage {
                amount: Expr::Divide {
                    left: var(SNAPSHOT).into(),
                    right: Expr::Maximum {
                        left: n(1.).into(),
                        right: var(COUNT).into(),
                    }
                    .into(),
                },
                target: Target::AllEnemies,
            },
            Effect::AttackFinish,
            set(RECORD, n(0.)),
            set(SNAPSHOT, n(0.)),
        ]);
    } else {
        // DamagePerformFinish 后才挂易伤，ModifySPNew 读取 Skill03 第二项。
        effects.extend([
            Effect::AttackFinish,
            Effect::AddModifier {
                id: scoped(VULNERABILITY, owner),
                target: Target::AllEnemies,
                stacks: n(1.),
            },
            Effect::RegenerateEnergy {
                amount: n(60.),
                target: Target::SelfUnit,
            },
        ]);
    }
    Action {
        id: if ultimate { ULTIMATE } else { SKILL }.into(),
        kind: if ultimate {
            ActionKind::Ultimate
        } else {
            ActionKind::Skill
        },
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: if ultimate { 120. } else { 0. },
        energy_gain: 0.,
        effects,
    }
}

/// 累计我方对敌的非真伤，含护盾吸收量，扣除溢出。每次命中读取当前植入物加成。
fn record(rate: f64) -> Effect {
    let ratio = Expr::Add {
        left: n(rate).into(),
        right: var(BONUS).into(),
    };
    let gain = Expr::Multiply {
        left: Expr::Event {
            field: EventValue::EffectiveDamage,
        }
        .into(),
        right: ratio.into(),
    };
    Effect::Conditional {
        condition: Condition::All {
            conditions: vec![
                Condition::TeamDamageToEnemy,
                Condition::Not {
                    condition: Box::new(Condition::HitAttackType {
                        attack_type: AttackType::TrueDamage,
                    }),
                },
            ],
        },
        then_effects: vec![set(
            RECORD,
            Expr::Add {
                left: var(RECORD).into(),
                right: gain.into(),
            },
        )],
        else_effects: vec![],
    }
}

/// 安装后台面板、植入物、锁血、开拓意志与自动技能。
///
/// 星级生命与速度取自有效面板。353202 的临时换装和 353201 的节点开拓力由运营结算。
/// 星级超出一至三星、面板缺失或同名变量和修饰已占用时返回错误。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Pam requires 1 to 3 stars".into()),
    };
    let owner = scene.owner().to_owned();
    // 星级生命、速度由有效面板提供。RankAttachment 各星魂均无额外修正。
    let front_base = [100., 160., 220.][i];
    let back_base = [200., 320., 2000.][i];
    scene
        .set_panel_base(Some(front_base), Some(back_base), 0.25, 0.)
        .map_err(|_| "missing Pam panel")?;
    // 每件装备各加一次后台强度。353201 的监听按施加者与能力替换，同名效果只装一次。
    let enhanced_record = input.equipment_ids.contains(&POWER);
    for &id in &input.equipment_ids {
        if matches!(id, POWER | PRIVILEGE) {
            scene.add_back_strength(0.2);
        }
    }
    scene.set_variable(BONUS, if enhanced_record { 0.2 } else { 0. })?;
    for key in [RECORD, SNAPSHOT, COUNT] {
        scene.set_variable(key, 0.)?;
    }
    let mut register = |key: ModifierKey, change, lifetime| -> Result<(), String> {
        let id = scoped(key, &owner);
        scene
            .register_modifier(
                &id,
                ModifierDefinition {
                    properties: vec![change],
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime,
                },
                None,
            )
            .map_err(|id| format!("conflicting Pam modifier {id}"))
    };
    register(
        VULNERABILITY,
        PropertyChange {
            property: Property::Vulnerability,
            value: n([0.3, 0.4, 0.6][i]),
        },
        Some(Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks: 2,
        }),
    )?;
    // StageAbility 的 ExtraSpeedAddedRatio3 读取 Skill02 第四项减一。
    register(
        SPEED,
        PropertyChange {
            property: Property::Conversion {
                target: Attribute::Speed,
                layer: Layer::Extra,
            },
            value: Expr::Multiply {
                left: Expr::Attribute {
                    stat: Attribute::Speed,
                    read: Read::Basic,
                }
                .into(),
                right: n([1.6, 2., 2.4][i] - 1.).into(),
            },
        },
        None,
    )?;
    let trigger = |event, subject, effect| Trigger {
        owner: owner.clone(),
        event,
        subject,
        action: None,
        effects: vec![effect],
        uses: 0,
        expires_on: None,
        duration: 0,
    };
    let boost = Effect::AddModifier {
        id: scoped(SPEED, &owner),
        target: Target::SelfUnit,
        stacks: n(1.),
    };
    scene.add_opening(priority::EnterBattle::CharacterBuff, vec![boost.clone()]);
    scene.add_triggers([
        trigger(BattleEvent::Revive, Some(owner.clone()), boost),
        // StageAbility.LockHP 按生命上限的 0.1% 保底，在退场判定前恢复。
        trigger(
            BattleEvent::HpLost,
            Some(owner.clone()),
            Effect::RestoreEventHp { fraction: 0.001 },
        ),
        trigger(BattleEvent::DamageResolved, None, record([0.3, 0.4, 1.][i])),
    ]);
    if enhanced_record {
        // GridFight_Equipment_05 的 353201 监听自身 OnAfterAction，含终结技。
        scene.add_trigger(trigger(
            BattleEvent::ActionEnd,
            Some(owner.clone()),
            Effect::RegenerateEnergy {
                amount: n(10.),
                target: Target::SelfUnit,
            },
        ));
    }
    // 4.8 的 Base_GridFight_BE_DefaultAttack 偏好当前生命最低者，沿用默认选敌。
    // 两招均命中全体。满能量即进入自动终结技队列，按 DamageAfterHeal 排序。
    scene.set_automatic();
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageAfterHeal);
    scene.add_action(attack(input, i, false, &owner));
    scene.add_action(attack(input, i, true, &owner));
    Ok(())
}
