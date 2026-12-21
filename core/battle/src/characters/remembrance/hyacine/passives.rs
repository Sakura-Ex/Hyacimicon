use super::*;

const TRACES: &str = "hyacine.traces";
const TECHNIQUE: &str = "hyacine.technique";
const SPEED: &str = "hyacine.speed";
const PEN: &str = "hyacine.penetration";

pub(super) fn traces(m: &mut Mechanics, input: &CharacterBuild) -> Result<(), String> {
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
        status(m, TRACES, properties, 1, None)?;

        listen(
            m,
            &input.owner,
            BattleEvent::BattleStart,
            None,
            vec![apply(TRACES, SelfUnit)],
        );
    }

    if input.technique {
        status(
            m,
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
        listen(
            m,
            &input.owner,
            BattleEvent::BattleStart,
            None,
            vec![heal(AllAllies, 0.3, 600.), apply(TECHNIQUE, AllAllies)],
        );
    }

    Ok(())
}

pub(crate) fn eidolons(
    m: &mut Mechanics,
    input: &CharacterBuild,
    back: bool,
) -> Result<(), String> {
    let owner = &input.owner;

    if input.eidolons >= 1 {
        let effect = heal(EventSource, 0.08, 0.);

        // 后台配置 1126 的 OnListenAfterAttack 仅匹配 AllLightTeam。
        // 保留前台忆灵，排除后台角色和敌方攻击者。
        let eligible = if back {
            Condition::EventSourceOnRow {
                row: BattleRow::Front,
                roster_only: false,
            }
        } else {
            has(SUNNY, SelfUnit)
        };

        listen(
            m,
            owner,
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
            m,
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
            m,
            owner,
            BattleEvent::AllyHpLost,
            None,
            // 后台配置 1429 的 OnListenHPChange 同样限定 AllLightTeam。
            vec![on_ally_loss(back, apply(SPEED, EventTarget))],
        );
    }

    if input.eidolons >= 6 {
        let id = format!("{owner}/ica");

        status(
            m,
            PEN,
            vec![change(
                Property::Bonus(Attribute::ResistancePenetration),
                0.2,
            )],
            1,
            None,
        )?;

        // 后台配置 6261 的光环排除战斗事件，直接覆盖前台及小伊卡。
        // 前台风堇自身获得穿透，小伊卡通过动态继承获得同一份加成。
        let grant = if back {
            front(vec![apply(PEN, ContextTarget)])
        } else {
            others(vec![apply(PEN, ContextTarget)])
        };

        listen(
            m,
            owner,
            BattleEvent::MemospriteEnter,
            Some(&id),
            vec![grant],
        );

        listen(
            m,
            owner,
            BattleEvent::MemospriteExit,
            Some(&id),
            vec![remove(PEN, AllAllies)],
        );
    }

    Ok(())
}
