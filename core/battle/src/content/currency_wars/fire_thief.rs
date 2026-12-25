//! 4.8.0（1d1c113d0）S2 盗火行者。GridFight_Origin_300202_StageAbility、图鉴 traits-030。
use crate::{
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
};

/// 盗取进度与本体和后台的私有槽分开登记，变身结束时交还白厄。
const STOLEN: VariableKey = VariableKey::new(11, "fire_thief.stolen");
const ATTACK: ActionKey = ActionKey::new("fire_thief.attack");

fn number(value: f64) -> Expr {
    Expr::Constant { value }
}

fn attack(flame: f64, cap: f64) -> Action {
    Action {
        id: ATTACK.into(),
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

/// 激活羁绊后登记独立进度槽，已有同名值或槽位冲突时向装配方返回错误。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    build: &CharacterBuild,
    team: &TeamBuild,
    flame: f64,
) -> Result<(), String> {
    let traits = if scene.trait_status().is_empty() {
        &team.trait_status
    } else {
        scene.trait_status()
    };
    if !traits
        .iter()
        .any(|t| t.id == Some(300202) && t.active_threshold > 0)
    {
        return Ok(());
    }
    scene.set_variable(STOLEN, 0.)?;
    let back = scene.row() == BattleRow::Back;
    let enhanced = back && build.eidolons >= 2;
    if back {
        scene.add_team_damage_bonus(0.03 * flame);
    } else {
        scene.add_damage_bonus(0.02 * flame)?;
        let base = scene.ensure_base_speed(94.);
        scene.add_speed(base * 0.02 * flame);
    }
    let id = scene.add_fire_thief(
        STOLEN.name(),
        back,
        200. * (1. + 0.01 * flame),
        attack(flame, if enhanced { 28. } else { 18. }),
    )?;
    let control = |active, immediate| Effect::ControlSummon {
        id: id.clone(),
        active,
        immediate,
    };
    if !back {
        // 由本体在交接前启用、归队后停用。昔涟续期时保留召唤物的行动进度。
        scene.link_fire_thief(STOLEN.name(), control(true, false), control(false, false))?;
    } else if enhanced {
        let owner = scene.owner().to_owned();
        scene.add_trigger(Trigger {
            event: BattleEvent::ActionEnd,
            owner: owner.clone(),
            subject: Some(owner),
            action: Some(super::characters::destruction::phainon::BACK_SKILL.into()),
            uses: 0,
            expires_on: None,
            duration: 0,
            effects: vec![control(true, true)],
        });
    }
    Ok(())
}
