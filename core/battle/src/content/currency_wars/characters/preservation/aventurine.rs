//! 4.7 S2 普通砂金。面板和幸运一击率取 GridFightRoleStar、RankAttachment 与 RoleGlobalModifier。
use crate::{
    content::characters::preservation::aventurine::{self as base, Rules},
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetContextField},
    mechanics::attributes::Attribute,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use Target::ContextTarget;

const STAKE_COST: f64 = 10.;
const STAKE: VariableKey = VariableKey::new(6, "aventurine.stake");
const LAST: VariableKey = VariableKey::new(7, "aventurine.last_roll");
const ROLL: VariableKey = VariableKey::new(8, "aventurine.roll");
const JACKPOTS: VariableKey = VariableKey::new(9, "aventurine.jackpots");
const WIN: &str = "aventurine.winner_takes_all";
const GROUP: &str = "aventurine.final_group";
const RES_DOWN: &str = "aventurine.back.resistance";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

fn at_least(key: VariableKey, right: Expr) -> Condition {
    Condition::Compare {
        left: key.read_or(0.),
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
                    left: LAST.read_or(0.),
                    comparison: Comparison::Less,
                    right: n(10.),
                },
            ],
        },
        vec![
            draw(8),
            branch(
                at_least(ROLL, LAST.read_or(0.)),
                vec![ROLL.set(add(ROLL.read_or(0.), n(1.)))],
                vec![],
            ),
        ],
        vec![draw(9)],
    );
    let accumulate = STAKE.set(add(STAKE.read_or(0.), ROLL.read_or(0.)));
    // 前台将直接中奖写作十点注金，后台单独记待触发次数。两者都保留此前的余数。
    let credit = if back {
        branch(
            at_least(ROLL, n(10.)),
            vec![JACKPOTS.set(add(JACKPOTS.read_or(0.), n(1.)))],
            vec![accumulate],
        )
    } else {
        accumulate
    };
    vec![
        ROLL.set(n(0.)),
        Effect::DynamicChance {
            probability,
            effects: vec![ROLL.set(n(10.))],
        },
        branch(
            Condition::Compare {
                left: ROLL.read_or(0.),
                comparison: Comparison::Equal,
                right: n(0.),
            },
            vec![ordinary],
            vec![],
        ),
        LAST.set(ROLL.read_or(0.)),
        credit,
    ]
}

fn win_ready() -> Condition {
    Condition::Any {
        conditions: vec![at_least(STAKE, n(STAKE_COST)), at_least(JACKPOTS, n(1.))],
    }
}

fn request_win() -> Effect {
    branch(
        Condition::All {
            conditions: vec![
                win_ready(),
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
        at_least(STAKE, n(STAKE_COST)),
        vec![STAKE.set(add(STAKE.read_or(0.), n(-STAKE_COST)))],
        vec![JACKPOTS.set(add(JACKPOTS.read_or(0.), n(-1.)))],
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
            // 本轮分组到攻击结束为止，转阶段中的目标也要退出分组。
            Effect::RevokeModifier { id: GROUP.into() },
        ],
    }
}

fn trigger(event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: String::new(),
        event,
        subject: None,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    }
}

fn define(
    scene: &mut CharacterSetup<'_>,
    id: &str,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id,
            ModifierDefinition {
                properties,
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
            },
            None,
        )
        .map_err(|id| format!("conflicting Aventurine modifier {id}"))
}

fn back_passives(scene: &mut CharacterSetup<'_>, input: &CharacterBuild) -> Result<(), String> {
    let mut lock = trigger(
        BattleEvent::HpLost,
        vec![Effect::RestoreEventHp { fraction: 0.001 }],
    );
    lock.subject = Some(scene.owner().into());
    scene.add_trigger(lock);
    if input.eidolons >= 2 {
        define(
            scene,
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
            scene.add_trigger(trigger(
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
    r.cap = 3.;
    r.crit_taken = [0.4, 0.6, 1.][i];
    if back {
        r.shield_row = Some(BattleRow::Front);
        r.follow_shield = true;
        r.self_hit_bonus = 0.;
        r.self_only_control = false;
        r.hit_energy = 0.;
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
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _team: &TeamBuild,
) -> Result<(), String> {
    let i = usize::from(input.stars - 1);
    let back = scene.row() == BattleRow::Back;
    // 0 至 5 号槽留给共用天赋、终结技和秘技，前后台各自累计下注和中奖次数。
    for key in [STAKE, LAST, ROLL, JACKPOTS] {
        scene.declare_variable(key)?;
    }
    define(scene, GROUP, vec![])?;
    let base_strength = [175., 280., 500.][i];
    scene
        .set_panel_base(Some(base_strength), Some(base_strength), 2., 0.1)
        .map_err(|_| "missing Aventurine panel")?;
    // PC01 前台的第一个参数未绑定防御属性。幸运一击率由 GridFightRoleGlobalModifier 提供。
    let luck = [0.1, 0.15, 0.25][i];
    scene.add_lucky_hit_rate(luck, luck);
    if back {
        let ranks = u8::from(input.eidolons >= 3) + u8::from(input.eidolons >= 5);
        let bonus = 0.03 * f64::from(ranks);
        scene.add_team_multiplier(bonus, bonus);
        scene.scale_speed([1.6, 2., 2.4][i]);
        scene.add_crit_rate(0.5);
        back_passives(scene, input)?;
    }
    // 终结技和追击都先下注，原攻击及补盾结束后再检查兑奖。
    let skills = if back {
        scene.set_automatic();
        base::Skills {
            basic: None,
            skill_cost: 0,
            technique_uses: None,
            opening_shield: true,
            defense_crit: false,
        }
    } else {
        base::Skills::new(input)
    };
    base::install_with_rules(scene, input, rules(input, i, back), skills, |mut action| {
        action.effects.splice(0..0, wager(back));
        action.effects.push(request_win());
        action
    })?;
    let ratio = if back {
        [30., 37.5, 54.][i]
    } else {
        [12., 15., 21.6][i]
    };
    scene.add_action(winner(ratio));
    scene.set_insert_ability_priority(WIN, InsertAbilityPriority::Attack);
    // 赢家通吃与盲注追击彼此独立，兑奖时优先扣筹码，下一次结算再检查剩余奖次。
    scene.add_persistent_listener(
        win_ready(),
        PersistentResponse::FollowUp { action: WIN.into() },
    );
    for event in [
        BattleEvent::WaveStart,
        BattleEvent::EnemyPhaseChanged,
        BattleEvent::EnemyReinforced,
    ] {
        scene.add_trigger(trigger(event, vec![request_win()]));
    }
    Ok(())
}
