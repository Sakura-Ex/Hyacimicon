//! 用连续群攻击中同一对目标，核对分摊、即时自救和延后退场的顺序。
use super::*;
use battle_core::expression::Expression;

/// 护卫分摊一半伤害。沿用父模块每次分摊加 1 点能量的记录，指定事件每次加 10 点。
fn deferred_scene(hits: &[f64], counted: BattleEvent) -> Scenario {
    let effects = hits
        .iter()
        .map(|&n| damage(n, Target::AllEnemies))
        .collect();
    let mut s = scene(
        AttackShareRecipient::Alive,
        vec![Effect::DeferDeathSettlement { effects }],
    );
    s.mechanics.damage_shares.insert("guard".into(), 0.5);
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        counted,
        vec![Effect::Energy {
            amount: 10.,
            target: Target::SelfUnit,
        }],
    ));
    s
}

/// 护卫首段因分摊归零，队友第二段归零。两人都承受第三段直击，护卫施救后才退场。
#[test]
fn pending_guard_rescues_a_later_casualty_before_leaving() {
    let mut s = deferred_scene(&[100., 100., 10.], BattleEvent::Hit);
    s.waves[0][0].initial_hp = 125.;
    s.waves[0][1].initial_hp = 80.;
    s.mechanics.register_trigger(Trigger {
        subject: Some(ALLY.into()),
        ..Trigger::new(
            GUARD,
            BattleEvent::BeforeIncapacitation,
            vec![Effect::PreventDeathByHealer {
                ratio: 0.,
                flat: 60.,
            }],
        )
    });
    s.allies[0].actions[0]
        .effects
        .push(damage(10., Target::AllEnemies));

    let r = simulate(&s, 42).unwrap();
    // 范围内三段各命中两人，只有首段发生分摊。范围外只命中获救的队友。
    close(state(&r, HERO).energy, 71.);
    assert!(!state(&r, GUARD).alive);
    close(state(&r, ALLY).hp, 50.);
    close(state(&r, ALLY).accumulated_hp_loss, 90.);
}

/// 首段损血时自救，第二段重新归零。仅第二次归零触发濒死判定并提供死亡事件的损血量。
#[test]
fn immediate_rescue_leaves_only_the_second_lethal_hit_to_settle() {
    let mut s = deferred_scene(&[100., 140.], BattleEvent::BeforeIncapacitation);
    s.waves[0][1].initial_hp = 35.;
    s.mechanics.register_trigger(Trigger {
        subject: Some(ALLY.into()),
        uses: 1,
        ..Trigger::new(
            ALLY,
            BattleEvent::HpLost,
            vec![Effect::RestoreEventHpPoints { amount: 60. }],
        )
    });
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::Death,
        vec![Effect::SetDynamicValue {
            key: "lethal_loss".into(),
            target: Target::SelfUnit,
            value: Expression::Event {
                field: EventValue::HpLoss,
            },
        }],
    ));

    let r = simulate(&s, 42).unwrap();
    let hero = state(&r, HERO);
    close(hero.energy, 12.);
    close(hero.dynamic_values[&"lethal_loss".into()], 60.);
    assert!(!state(&r, ALLY).alive);
    close(state(&r, ALLY).accumulated_hp_loss, 95.);
}
