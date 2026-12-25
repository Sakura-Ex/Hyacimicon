//! 风堇本体行迹、秘技和前后台共用的星魂监听。
use super::*;

const TRACES: ModifierKey = ModifierKey::new("hyacine.traces");
const TECHNIQUE: ModifierKey = ModifierKey::new("hyacine.technique");
const SPEED: ModifierKey = ModifierKey::new("hyacine.speed");
const PEN: ModifierKey = ModifierKey::new("hyacine.penetration");

/// 按解锁情况安装行迹，并在首次召唤前结算秘技治疗。
pub(super) fn traces(scene: &mut CharacterSetup<'_>, input: &CharacterBuild) -> Result<(), String> {
    let mut properties = vec![];

    if input.traces.b1 {
        properties.push(change(Property::Bonus(Attribute::CritRate), 1.));
        properties.push(change(Property::HealingBonusBelowHalf, 0.25));
    }

    if input.traces.b2 {
        properties.push(change(Property::EffectRes, 0.5));
    }

    if input.traces.b3 {
        properties.push(change(
            Property::MaxHpRatioAboveSpeed { threshold: 200 },
            0.2,
        ));

        let excess = Expr::Maximum {
            left: n(0.).into(),
            right: add(
                Expr::Attribute {
                    stat: Attribute::Speed,
                    read: Read::Total,
                },
                n(-200.),
            )
            .into(),
        };

        let convert = |target, value| PropertyChange {
            property: Property::Conversion {
                target,
                layer: Layer::Extra,
            },
            value,
        };

        properties.push(convert(
            Attribute::HealingBonus,
            mul(
                Expr::Minimum {
                    left: excess.clone().into(),
                    right: n(200.).into(),
                },
                0.01,
            ),
        ));

        if input.eidolons >= 4 {
            properties.push(convert(Attribute::CritDamage, mul(excess, 0.02)));
        }
    }

    if !properties.is_empty() {
        status(scene, TRACES, properties, 1, None)?;

        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![apply(TRACES, SelfUnit)],
        );
    }

    if input.technique {
        status(
            scene,
            TECHNIQUE,
            vec![change(Property::MaxHpRatio, 0.2)],
            1,
            Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
        )?;

        // 治疗先于生命上限提高，战斗开始时的治疗同样进入累计记录。
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![heal(AllAllies, 0.3, 600.), apply(TECHNIQUE, AllAllies)],
        );
    }

    Ok(())
}

/// 安装一魂攻击后治疗、二魂失血加速与六魂穿透，由形态指定生效范围。
pub(crate) fn eidolons(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    eligible: Condition,
    loss_row: Option<BattleRow>,
    penetration: impl FnOnce(Vec<Effect>) -> Effect,
) -> Result<(), String> {
    let owner = &input.owner;

    if input.eidolons >= 1 {
        let effect = heal(EventSource, 0.08, 0.);

        listen(
            scene,
            BattleEvent::AfterAttack,
            None,
            vec![when(
                Condition::All {
                    conditions: vec![Condition::EventSourceInTeam, eligible],
                },
                vec![effect],
            )],
        );
    }

    if input.eidolons >= 2 {
        status(
            scene,
            SPEED,
            vec![change(Property::SpeedAddedRatio, 0.3)],
            1,
            Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
        )?;

        listen(
            scene,
            BattleEvent::AllyHpLost,
            None,
            vec![on_ally_loss(loss_row, apply(SPEED, EventTarget))],
        );
    }

    if input.eidolons >= 6 {
        let id = format!("{owner}/ica");

        status(
            scene,
            PEN,
            vec![change(
                Property::Bonus(Attribute::ResistancePenetration),
                0.2,
            )],
            1,
            None,
        )?;

        let grant = penetration(vec![apply(PEN, ContextTarget)]);

        listen(scene, BattleEvent::MemospriteEnter, Some(&id), vec![grant]);

        listen(
            scene,
            BattleEvent::MemospriteExit,
            Some(&id),
            vec![remove(PEN, AllAllies)],
        );
    }

    Ok(())
}
