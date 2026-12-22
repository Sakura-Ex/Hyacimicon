//! 4.7 S2 盗火行者。GridFight_Origin_300202_StageAbility、图鉴 traits-030。
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    model::*,
};

const STOLEN: &str = "fire_thief.stolen";

fn number(value: f64) -> Expr {
    Expr::Constant { value }
}

fn attack(flame: f64, cap: f64) -> Action {
    Action {
        id: "fire_thief.attack".into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![
            Effect::ElementalDamage {
                scale: Scale::Attack,
                ratio: number(10. + 0.1 * flame),
                flat: number(0.),
                element: DamageElement::Fixed {
                    element: Element::Physical,
                },
                attack_type: AttackType::Pursued,
                can_crit: true,
                target: Target::AllEnemies,
            },
            // 每次行动只盗取一次，跨波次及再次变身保留。
            Effect::SetDynamicValue {
                key: STOLEN.into(),
                target: Target::SelfUnit,
                value: Expr::Minimum {
                    left: number(cap).into(),
                    right: Expr::Add {
                        left: Expr::Variable { key: STOLEN.into() }.into(),
                        right: number(3.).into(),
                    }
                    .into(),
                },
            },
        ],
    }
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    build: &CharacterBuild,
    team: &TeamBuild,
    flame: f64,
) -> Result<(), String> {
    let m = &mut *scene.mechanics;
    let traits = if m.trait_status.is_empty() {
        &team.trait_status
    } else {
        &m.trait_status
    };
    if !traits
        .iter()
        .any(|t| t.id == Some(300202) && t.active_threshold > 0)
    {
        return Ok(());
    }
    let owner = &build.owner;
    let index = scene
        .allies
        .iter()
        .position(|u| u.id == *owner)
        .ok_or("missing fire thief owner")?;
    let back = m.ally_row(index) == BattleRow::Back;
    let enhanced = back && build.eidolons >= 2;
    let unit = &mut scene.allies[index];
    if back {
        for panel in &mut m.currency_wars {
            panel.damage_bonus += 0.03 * flame;
        }
    } else {
        m.currency_wars
            .get_mut(index)
            .ok_or("missing Phainon panel")?
            .damage_bonus += 0.02 * flame;
        let base = *m.base_speed.entry(owner.clone()).or_insert(94.);
        unit.stats.speed += base * 0.02 * flame;
    }
    m.dynamic_values
        .entry(owner.clone())
        .or_default()
        .insert(STOLEN.into(), 0.);
    m.challenge_reduction = Some((owner.clone(), STOLEN.into()));
    let id = format!("{owner}.fire_thief");
    m.controlled_summons.insert(id.clone(), back);
    m.traditional_summons.push(TraditionalSummon {
        id: id.clone(),
        owner: owner.clone(),
        stats: Stats {
            speed: 200. * (1. + 0.01 * flame),
            ..unit.stats.clone()
        },
        action: attack(flame, if enhanced { 28. } else { 18. }),
    });
    let control = |active, immediate| Effect::ControlSummon {
        id: id.clone(),
        active,
        immediate,
    };
    if !back {
        // 由本体在交接前启用、归队后停用。昔涟续期时保留召唤物的行动进度。
        let ultimate = unit
            .actions
            .iter_mut()
            .find(|action| action.kind == ActionKind::Ultimate)
            .ok_or("missing Phainon ultimate")?;
        ultimate.effects.push(control(true, false));
        let form = m
            .transformations
            .get_mut(owner)
            .ok_or("missing Phainon transformation")?;
        form.returned_values.push(STOLEN.into());
        form.end_effects.push(control(false, false));
    } else if enhanced {
        m.triggers.push(Trigger {
            event: BattleEvent::ActionEnd,
            owner: owner.clone(),
            subject: Some(owner.clone()),
            action: Some("phainon.back.skill".into()),
            uses: 0,
            expires_on: None,
            duration: 0,
            effects: vec![control(true, true)],
        });
    }
    Ok(())
}
