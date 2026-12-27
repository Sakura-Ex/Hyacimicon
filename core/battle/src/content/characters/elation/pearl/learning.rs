//! 模特儿切换、学习次数和终结技授予的额外回合。
use super::*;
use crate::expression::TargetContextField;
use Target::{AbilityTarget, ContextTarget, SelfUnit, TeamAuraRecipients};

fn clear_form() -> [Effect; 3] {
    [
        revoke(ELATION_MODEL),
        revoke(OTHER_MODEL),
        revoke(MODEL_BONUS_DAMAGE),
    ]
}

fn clear(kit: &Kit) -> Vec<Effect> {
    let mut effects = vec![revoke(DEEP_LEARNING), revoke(MODEL)];
    if kit.back {
        effects.push(revoke(ELATION_MODEL));
    } else {
        effects.extend(clear_form());
    }
    if kit.rank >= 6 {
        effects.push(revoke(RES_PEN));
    }
    effects
}

fn begin(kit: &Kit) -> Vec<Effect> {
    let mut effects = vec![grant(DEEP_LEARNING, SelfUnit)];
    if kit.rank >= 6 {
        effects.push(grant(RES_PEN, TeamAuraRecipients));
    }
    if kit.back {
        effects.push(grant(ELATION_MODEL, SelfUnit));
    }
    effects
}

fn back_model(target: Target) -> Vec<Effect> {
    vec![grant(MODEL, target), grant(ENERGY_REFUND, target)]
}

fn learn(kit: &Kit, team: &Team, target: Target, charges: f64) -> Vec<Effect> {
    let mut effects = vec![grant(MODEL, target), CHARGES.set(n(charges))];
    effects.extend(begin(kit));
    for (&id, &path) in &team.paths {
        if path == CharacterPath::Elation {
            effects.push(each(
                TargetArea::AllyIncludingUnselectable(id),
                vec![when(
                    has(MODEL, ContextTarget),
                    vec![grant(ELATION_MODEL, SelfUnit)],
                )],
            ));
        }
    }
    let mut enhanced = vec![grant(MODEL_BONUS_DAMAGE, SelfUnit)];
    if kit.refund > 0. {
        enhanced.push(grant(ENERGY_REFUND, target));
    }
    effects.push(Effect::Conditional {
        condition: has(ELATION_MODEL, SelfUnit),
        then_effects: enhanced,
        else_effects: vec![grant(OTHER_MODEL, SelfUnit)],
    });
    effects
}

fn advance(kit: &Kit, owner: UnitId, team: &Team) -> Vec<Effect> {
    let fraction = match kit.count {
        0 | 1 => kit.p.advance_one,
        2 => kit.p.advance_two,
        _ => kit.p.advance_three_plus,
    };
    let primary = Effect::AdvanceByTurn {
        fraction,
        target: AbilityTarget,
    };
    let mut effects = Vec::new();
    if kit.rank >= 2 {
        for (&id, &path) in &team.paths {
            if id != owner && path == CharacterPath::Elation {
                effects.push(each(
                    TargetArea::AllyIncludingUnselectable(id),
                    vec![when(
                        Condition::Compare {
                            left: Expr::TargetContext {
                                field: TargetContextField::IsPrimary,
                            },
                            comparison: Comparison::Equal,
                            right: n(0.),
                        },
                        vec![Effect::AdvanceByTurn {
                            fraction,
                            target: ContextTarget,
                        }],
                    )],
                ));
            }
        }
    }
    if kit.back {
        effects.insert(0, primary);
    } else {
        effects.push(primary);
    }
    effects
}

/// 推进行动，在四名欢愉角色参战时申请额外回合，随后切换学习目标。
pub(super) fn ultimate(kit: &Kit, owner: UnitId, team: &Team) -> Action {
    let p = &kit.p;
    let mut effects = Vec::new();
    if !kit.back {
        effects.extend(clear_form());
    }
    effects.extend(advance(kit, owner, team));
    if kit.count >= 4 {
        let multiplier = if kit.rank >= 2 {
            1. + bonus::E2_EXTRA_TURN_BONUS
        } else {
            1.
        };
        let retention = if crate::content::characters::elation::aha::enhanced_passive(team) {
            0.2
        } else {
            0.1
        };
        effects.push(Effect::RequestElationTurn {
            target: AbilityTarget,
            priority: InsertActionPriority::Normal,
            bonus: ElationTurnBonus {
                punchlines: p.extra_turn_punchlines * multiplier,
                banger: p.extra_turn_banger * multiplier,
                promoted_punchline_retention: retention,
                promoted_banger_retention: retention,
            },
        });
    }
    effects.push(Effect::GainBanger {
        amount: p.ultimate_banger,
    });
    effects.push(revoke(MODEL));
    if kit.refund > 0. {
        effects.push(revoke(ENERGY_REFUND));
    }
    if kit.back {
        effects.extend(back_model(AbilityTarget));
        effects.extend(begin(kit));
    } else {
        effects.extend(learn(kit, team, AbilityTarget, p.learning_charges));
    }
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        energy_cost: p.ultimate_cost,
        energy_gain: p.ultimate_energy,
        sp_gain: 0,
        sp_cost: 0,
        effects,
    }
}

/// 按入战时的模特儿和学习状态登记开场效果、学习进度和返能条件。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    kit: &Kit,
    initial: Option<UnitId>,
) -> Result<(), String> {
    let owner = scene.owner();
    if kit.back {
        let mut opening = begin(kit);
        opening.push(Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::RosterRowIncludingUnselectable(BattleRow::Front),
                order: TargetOrder::HighestScore,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: back_model(ContextTarget),
        });
        scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    } else {
        scene.set_variable(CHARGES, 0.)?;
        if b.technique || b.technique_uses > 0 {
            let mut opening = Vec::new();
            if let Some(id) = initial {
                opening.push(each(
                    TargetArea::Ally(id),
                    learn(kit, team, ContextTarget, kit.p.technique_charges),
                ));
            }
            opening.push(Effect::GainBanger {
                amount: kit.p.technique_banger,
            });
            scene.add_opening(priority::EnterBattle::EarlyBuff, opening);
        }
        let expire = when(
            Condition::Compare {
                left: CHARGES.read(),
                comparison: Comparison::LessEqual,
                right: n(0.),
            },
            clear(kit),
        );
        for event in [BattleEvent::ActionEnd, BattleEvent::TurnStart] {
            scene.add_modifier_trigger(
                DEEP_LEARNING.name(),
                ModifierTrigger {
                    event,
                    effects: vec![expire.clone()],
                },
            )?;
        }
    }
    if kit.refund > 0. {
        scene.add_modifier_trigger(
            generated_listeners::REFUND_ENERGY_PARENT.name(),
            generated_listeners::refund_energy(kit.refund),
        )?;
    }
    if kit.rank >= 6 {
        for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
            listen(
                scene,
                event,
                None,
                vec![when(
                    all(vec![
                        Condition::EventTargetInTeam,
                        has(DEEP_LEARNING, SelfUnit),
                    ]),
                    vec![grant(RES_PEN, Target::EventTarget)],
                )],
            );
        }
    }
    let mut death = clear(kit);
    if kit.refund > 0. {
        death.push(revoke(ENERGY_REFUND));
    }
    if kit.back {
        death.push(revoke(NEXT_ATTACK));
    } else {
        death.push(CHARGES.set(n(0.)));
    }
    listen(scene, BattleEvent::Death, Some(owner), death);
    Ok(())
}
