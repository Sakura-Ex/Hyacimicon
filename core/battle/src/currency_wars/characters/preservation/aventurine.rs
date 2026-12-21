//! 4.7 S2 普通砂金。面板和幸运一击率取 GridFightRoleStar、RankAttachment 与 RoleGlobalModifier。
use crate::{
    characters::preservation::aventurine::{self as base, Rules},
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetContextField},
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use Target::{ContextTarget, SelfUnit};

const STAKE: &str = "aventurine.stake";
const LAST: &str = "aventurine.last_roll";
const ROLL: &str = "aventurine.roll";
const JACKPOTS: &str = "aventurine.jackpots";
const WIN: &str = "aventurine.winner_takes_all";
const GROUP: &str = "aventurine.final_group";
const RES_DOWN: &str = "aventurine.back.resistance";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn var(key: &str) -> Expr {
    Expr::VariableOrDefault {
        key: key.into(),
        default: 0.,
    }
}

fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        target: SelfUnit,
        key: key.into(),
        value,
    }
}

fn at_least(key: &str, right: Expr) -> Condition {
    Condition::Compare {
        left: var(key),
        comparison: Comparison::GreaterEqual,
        right,
    }
}

fn branch(condition: Condition, then_effects: Vec<Effect>, else_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects,
    }
}

fn draw(max: u32) -> Effect {
    Effect::RandomInteger {
        key: ROLL.into(),
        min: 1,
        max,
    }
}

// PreRoll 在盲注抽取和攻击前执行。未中奖时排除上次点数，直接从剩余八个值等概率抽取。
fn wager(back: bool) -> Vec<Effect> {
    let tiers = Expr::Floor {
        value: Expr::Divide {
            left: Expr::LuckyHitRate.into(),
            right: n(0.03).into(),
        }
        .into(),
    };
    let probability = Expr::Multiply {
        left: tiers.into(),
        right: n(0.01).into(),
    };
    let ordinary = branch(
        Condition::All {
            conditions: vec![
                at_least(LAST, n(1.)),
                Condition::Compare {
                    left: var(LAST),
                    comparison: Comparison::Less,
                    right: n(10.),
                },
            ],
        },
        vec![
            draw(8),
            branch(
                at_least(ROLL, var(LAST)),
                vec![set(ROLL, add(var(ROLL), n(1.)))],
                vec![],
            ),
        ],
        vec![draw(9)],
    );
    let accumulate = set(STAKE, add(var(STAKE), var(ROLL)));
    // 前台将直接中奖写作十点注金，后台单独记待触发次数。两者都保留此前的余数。
    let credit = if back {
        branch(
            at_least(ROLL, n(10.)),
            vec![set(JACKPOTS, add(var(JACKPOTS), n(1.)))],
            vec![accumulate],
        )
    } else {
        accumulate
    };
    vec![
        set(ROLL, n(0.)),
        Effect::DynamicChance {
            probability,
            effects: vec![set(ROLL, n(10.))],
        },
        branch(
            Condition::Compare {
                left: var(ROLL),
                comparison: Comparison::Equal,
                right: n(0.),
            },
            vec![ordinary],
            vec![],
        ),
        set(LAST, var(ROLL)),
        credit,
    ]
}

fn request_win() -> Effect {
    branch(
        Condition::All {
            conditions: vec![
                Condition::Any {
                    conditions: vec![at_least(STAKE, n(10.)), at_least(JACKPOTS, n(1.))],
                },
                Condition::HasSelectableEnemy,
                Condition::CanFollowUp,
            ],
        },
        vec![Effect::RequestUniqueFollowUp {
            action: WIN.into(),
            inherit_primary: false,
        }],
        vec![],
    )
}

fn winner(ratio: f64) -> Action {
    let spend = branch(
        at_least(STAKE, n(10.)),
        vec![set(STAKE, add(var(STAKE), n(-10.)))],
        vec![set(JACKPOTS, add(var(JACKPOTS), n(-1.)))],
    );
    // Insert_Enhance_Phase02 前三名逐人结算三段，其余至多四名按段共同受击。
    let hit = |fraction| Effect::ElementalDamage {
        scale: Scale::Defense,
        ratio: n(ratio * fraction),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Imaginary,
        },
        attack_type: AttackType::Direct,
        can_crit: true,
        target: ContextTarget,
    };
    let random = |count, effects| Effect::WithTargets {
        selection: TargetSelection {
            order: TargetOrder::Random,
            count,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    };
    let grouped = |target| Condition::HasModifier {
        id: GROUP.into(),
        target,
    };
    let first = random(
        Some(7),
        vec![
            hit(0.34),
            branch(
                Condition::Compare {
                    left: Expr::TargetContext {
                        field: TargetContextField::TargetIndex,
                    },
                    comparison: Comparison::LessEqual,
                    right: n(3.),
                },
                vec![hit(0.33), hit(0.33)],
                vec![Effect::AddModifier {
                    id: GROUP.into(),
                    target: ContextTarget,
                    stacks: n(1.),
                }],
            ),
        ],
    );
    let remaining = random(
        None,
        vec![branch(grouped(ContextTarget), vec![hit(0.33)], vec![])],
    );
    Action {
        id: WIN.into(),
        kind: ActionKind::FollowUp,
        energy_cost: 0.,
        energy_gain: 0.,
        sp_cost: 0,
        sp_gain: 0,
        effects: vec![
            spend,
            first,
            branch(
                grouped(Target::AllEnemies),
                vec![remaining.clone(), remaining],
                vec![],
            ),
            Effect::AttackFinish,
            Effect::RemoveModifier {
                id: GROUP.into(),
                from_any_source: false,
                target: Target::AllEnemies,
            },
            request_win(),
        ],
    }
}

fn trigger(input: &CharacterBuild, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: input.owner.clone(),
        event,
        subject: None,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    }
}

fn define(m: &mut Mechanics, id: &str, properties: Vec<PropertyChange>) -> Result<(), String> {
    if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
        return Err(format!("conflicting Aventurine modifier {id}"));
    }
    m.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            properties,
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            burn_ratio: None,
        },
    );
    Ok(())
}

fn back_passives(m: &mut Mechanics, input: &CharacterBuild) -> Result<(), String> {
    let mut lock = trigger(
        input,
        BattleEvent::HpLost,
        vec![Effect::RestoreEventHp { fraction: 0.001 }],
    );
    lock.subject = Some(input.owner.clone());
    m.triggers.push(lock);
    if input.eidolons >= 2 {
        define(
            m,
            RES_DOWN,
            vec![PropertyChange {
                property: Property::Bonus(Attribute::Resistance),
                value: n(-0.12),
            }],
        )?;
        for event in [
            BattleEvent::WaveStart,
            BattleEvent::EnemyReinforced,
            BattleEvent::EnemyPhaseChanged,
        ] {
            m.triggers.push(trigger(
                input,
                event,
                vec![Effect::AddModifier {
                    id: RES_DOWN.into(),
                    target: Target::AllEnemies,
                    stacks: n(1.),
                }],
            ));
        }
    }
    Ok(())
}

fn rules(input: &CharacterBuild, i: usize, back: bool) -> Rules {
    let mut r = Rules::new(input);
    r.back = back;
    r.cap = 3.;
    r.crit_taken = [0.4, 0.6, 1.][i];
    if back {
        r.opening_factor = 2.;
        r.shield_ratio = [0.36, 0.54, 0.72][i];
        r.shield_flat = [480., 720., 960.][i];
        r.ultimate = [5., 6.25, 9.][i];
        r.follow = [0.8, 1., 1.44][i];
        r.eff_res = 0.5;
        r.follow_shield_ratio = [0.072, 0.108, 0.144][i];
        r.follow_shield_flat = [96., 144., 192.][i];
        r.hit_points = 2.;
        r.ally_points = 1.;
        r.skill_energy = 30.;
        r.ult_energy = 5.;
        r.follow_energy = 10.;
    } else {
        // GridFightFrontSkill 13040202 各等级同比放大常规战技，追击补盾仍取行迹。
        let factor = [1.5, 2.25, 3.][i];
        r.shield_ratio *= factor;
        r.shield_flat *= factor;
        r.ultimate = [4., 5., 7.2][i];
    }
    r
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    _team: &TeamBuild,
) -> Result<(), String> {
    let i = usize::from(input.stars - 1);
    let m = &mut scene.mechanics;
    let back = m.ally_row(index) == BattleRow::Back;
    define(m, GROUP, vec![])?;
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Aventurine panel")?;
    panel.front.base = [175., 280., 500.][i];
    panel.back.base = panel.front.base;
    panel.base_correction = 2.;
    panel.correction_per_eidolon = 0.1;
    // PC01 前台的第一个参数未绑定防御属性。幸运一击率由 GridFightRoleGlobalModifier 提供。
    let luck = [0.1, 0.15, 0.25][i];
    panel.lucky_hit_rate += luck;
    let ranks = u8::from(input.eidolons >= 3) + u8::from(input.eidolons >= 5);
    for panel in &mut m.currency_wars {
        panel.lucky_hit_rate += luck;
        if back {
            panel.independent_multiplier += 0.03 * f64::from(ranks);
        }
    }
    if back {
        let unit = &mut scene.allies[index];
        let stage = [1.6, 2., 2.4][i];
        *m.base_speed
            .entry(input.owner.clone())
            .or_insert(unit.stats.speed) *= stage;
        unit.stats.speed *= stage;
        unit.stats.crit_rate += 0.5;
        back_passives(m, input)?;
    }
    base::install_with_rules(scene, index, input, rules(input, i, back))?;
    let actions = &mut scene.allies[index].actions;
    for id in [base::ULT, base::FOLLOW] {
        let action = actions
            .iter_mut()
            .find(|action| action.id == id)
            .ok_or_else(|| format!("missing Aventurine action {id}"))?;
        action.effects.splice(0..0, wager(back));
        action.effects.push(request_win());
    }
    let ratio = if back {
        [30., 37.5, 54.][i]
    } else {
        [12., 15., 21.6][i]
    };
    actions.push(winner(ratio));
    for event in [
        BattleEvent::WaveStart,
        BattleEvent::EnemyPhaseChanged,
        BattleEvent::EnemyReinforced,
        BattleEvent::TurnStart,
    ] {
        scene
            .mechanics
            .triggers
            .push(trigger(input, event, vec![request_win()]));
    }
    Ok(())
}
