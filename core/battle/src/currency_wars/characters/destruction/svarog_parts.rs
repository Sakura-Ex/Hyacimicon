//! 4.7 GridFightClaraEnhance 3005–3007，GridFightTraitMazebuffS2 110000047–049。
use crate::expression::{Expression as Expr, TargetHealthField};
use crate::model::*;

const BEETLE: &str = "svarog.beetle.charge";
const HOUND: &str = "svarog.hound.charge";
const FAST: &str = "svarog.fast_hand";
const SLOW: &str = "svarog.slow_hand";

fn number(value: f64) -> Expr {
    Expr::Constant { value }
}

fn read(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}

fn change(key: &str, amount: f64) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: Expr::Add {
            left: Box::new(read(key)),
            right: Box::new(number(amount)),
        },
        target: Target::SelfUnit,
    }
}

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn charged(key: &str) -> Condition {
    Condition::Compare {
        left: read(key),
        comparison: Comparison::Greater,
        right: number(0.),
    }
}

fn trigger(owner: &str, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: None,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    }
}

fn fraction(target: Target, ratio: f64) -> Expr {
    Expr::Multiply {
        left: Box::new(Expr::TargetHealth {
            target,
            field: TargetHealthField::MaxHp,
        }),
        right: Box::new(number(ratio)),
    }
}

fn summon(
    owner: &str,
    stats: &Stats,
    action: &str,
    slot: usize,
    speed: f64,
    effects: Vec<Effect>,
) -> TraditionalSummon {
    TraditionalSummon {
        id: format!("{action}/{owner}/{slot}"),
        owner: owner.into(),
        stats: Stats {
            speed,
            ..stats.clone()
        },
        action: Action {
            id: action.into(),
            kind: ActionKind::FollowUp,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 0.,
            effects,
        },
    }
}

fn install_hound(m: &mut Mechanics, owner: &str, stats: &Stats, ultra: bool) {
    let (speed, ratio) = if ultra { (400., 0.4) } else { (200., 0.2) };
    // Mecha02_00 的 HealHP 仅排除战斗事件，HPListener 另有 RemoveServant。
    let heal = Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Row(BattleRow::Front),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![Effect::DynamicHeal {
            target: Target::ContextTarget,
            amount: fraction(Target::ContextTarget, ratio),
        }],
    };
    let hound = summon(owner, stats, "svarog.hound", 0, speed, vec![heal]);
    // Mecha02_00 HPListener 对每次负变化检查现有生命，包含恰好半血。
    let threshold = |comparison, ratio| Condition::Compare {
        left: Expr::TargetHealth {
            target: Target::EventTarget,
            field: TargetHealthField::Hp,
        },
        comparison,
        right: fraction(Target::EventTarget, ratio),
    };
    m.triggers.push(trigger(
        &hound.id,
        BattleEvent::FrontCharacterHpLost,
        vec![when(
            Condition::All {
                conditions: vec![
                    charged(HOUND),
                    threshold(Comparison::LessEqual, 0.5),
                    threshold(Comparison::Greater, 1.0011718e-7),
                ],
            },
            vec![
                change(HOUND, -1.),
                Effect::Advance {
                    target: Target::SelfUnit,
                    fraction: 1.,
                },
            ],
        )],
    ));
    m.traditional_summons.push(hound);
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    svarog: &SvarogBuild,
) -> Result<(), String> {
    let unit = scene.allies.get(index).ok_or("missing Svarog owner")?;
    let owner = &unit.id;
    let m = &mut *scene.mechanics;
    let ultra = svarog.has(5001);
    for (id, key) in [(3005, BEETLE), (3006, HOUND)] {
        if svarog.has(id) {
            let values = m.dynamic_values.entry(owner.clone()).or_default();
            values.insert(key.into(), 0.);
            values.insert(format!("{key}.deployments"), 0.);
        }
    }
    if svarog.has(3005) {
        m.triggers.push(trigger(
            owner,
            BattleEvent::BeforeFrontCharacterDamage,
            vec![when(
                charged(BEETLE),
                vec![Effect::GuardAttackTarget, change(BEETLE, -1.)],
            )],
        ));
    }
    if svarog.has(3006) {
        install_hound(m, owner, &unit.stats, ultra);
    }
    if svarog.has(3007) {
        let (speed, ratio, limit) = if ultra {
            (400., 0.5, 8)
        } else {
            (200., 0.05, 4)
        };
        for (action, count) in [(FAST, 1), (SLOW, limit)] {
            for slot in 0..count {
                m.traditional_summons.push(summon(
                    owner,
                    &unit.stats,
                    action,
                    slot,
                    speed,
                    vec![
                        Effect::MaxHpTrueDamage {
                            ratio,
                            target: Target::EnemyRandomUniform,
                        },
                        Effect::DismissSummon,
                    ],
                ));
            }
        }
    }
    // 常规响指已在 BattleStart 调用 on_snap。单独安装部件也提供初始召唤。
    if !(3001..=3004).any(|id| svarog.has(id)) {
        let initial = on_snap(svarog);
        if !initial.is_empty() {
            m.triggers
                .push(trigger(owner, BattleEvent::BattleStart, initial));
        }
    }
    Ok(())
}

pub(crate) fn on_snap(svarog: &SvarogBuild) -> Vec<Effect> {
    let mut effects = Vec::new();
    let (amount, limit) = if svarog.has(5001) { (2., 4.) } else { (1., 2.) };
    for (id, key) in [(3005, BEETLE), (3006, HOUND)] {
        if !svarog.has(id) {
            continue;
        }
        // Svarog_00_Skill07_SummonSupport 首次生成给 1 点，后续才计入 RecoverCount。
        let count = format!("{key}.deployments");
        effects.push(Effect::Conditional {
            condition: charged(&count),
            then_effects: vec![when(
                Condition::Compare {
                    left: read(&count),
                    comparison: Comparison::Less,
                    right: number(limit + 1.),
                },
                vec![change(key, amount), change(&count, 1.)],
            )],
            else_effects: vec![change(key, 1.), change(&count, 1.)],
        });
    }
    if svarog.has(3007) {
        for (action, immediate) in [(FAST, true), (SLOW, false)] {
            effects.push(Effect::DeploySingleUseSummon {
                action: action.into(),
                immediate,
            });
        }
    }
    effects
}
