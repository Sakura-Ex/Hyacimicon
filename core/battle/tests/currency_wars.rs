mod acheron;
mod aglaea;
mod aha;
mod ashveil;
mod aventurine;
mod aventurine_sp;
mod blade;
mod blade_lineup;
mod blade_sp;
mod clara;
mod combo;
mod control;
mod cyrene;
mod damage;
mod first_six;
mod formation;
mod front_base;
mod fu_xuan;
mod hanya;
mod himeko_nova;
mod huohuo;
mod hyacine;
mod imbibitor_lunae;
mod installation;
mod jade;
mod jingliu;
mod kafka;
mod lineup;
mod permansor_terrae;
mod phainon;
mod pom_pom;
mod rappa;
#[cfg(feature = "diagnostics")]
mod reporter_photos;
mod serval;
mod speed;
mod starskiff;
mod tribbie;
mod xueyi;

/// 一组便于手算的量子伤害靶。取消随机幸运一击，保留引擎真实的行动和伤害结算。
fn quantum_scene(
    party: Vec<(battle_core::model::Unit, battle_core::model::BattleRow)>,
    enemies: usize,
) -> battle_core::model::Scenario {
    use crate::common::{scenario, unit};
    use battle_core::{
        elements::{Element, ElementProfile},
        model::*,
    };
    let (allies, rows): (Vec<_>, Vec<_>) = party.into_iter().unzip();
    let foes = (0..enemies)
        .map(|i| {
            let mut foe = unit(&format!("f{i}"), 1.);
            foe.stats.max_hp = 100_000.;
            foe.initial_hp = foe.stats.max_hp;
            foe
        })
        .collect();
    let mut s = scenario(allies, vec![foes]);
    s.max_actions = 1;
    s.mechanics.currency_wars = rows
        .into_iter()
        .map(|row| CurrencyWarsPanel {
            row,
            lucky_hit_rate: 0.,
            ..Default::default()
        })
        .collect();
    for u in s.allies.iter().chain(&s.waves[0]) {
        s.mechanics.element_profiles.insert(
            u.id.clone(),
            ElementProfile {
                damage_bonus: [(Element::Quantum, 0.)].into(),
                resistance: [(Element::Quantum, 0.)].into(),
            },
        );
    }
    s
}
fn play(
    s: &battle_core::model::Scenario,
    steps: &[(usize, battle_core::model::ActionKind, Option<&str>)],
) -> battle_core::model::BattleResult {
    use battle_core::{
        decision::DecisionPoint,
        engine::{BattleSession, BattleStep},
        model::ActionKind,
    };
    let mut session = BattleSession::new(s, 42).unwrap();
    let mut commands = steps.iter().peekable();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        if d.point == DecisionPoint::Insert
            && !matches!(commands.peek(), Some((_, ActionKind::Ultimate, _)))
        {
            session.submit(id, None).unwrap();
            continue;
        }
        let &(actor, kind, target) = commands.next().expect("missing decision");
        let op = d
            .legal
            .iter()
            .find(|o| o.actor == actor && s.allies[actor].actions[o.action].kind == kind)
            .unwrap()
            .clone();
        if let Some(t) = target {
            session.submit_targeted(id, op, t).unwrap();
        } else {
            session.submit(id, Some(op)).unwrap();
        }
    }
    assert!(commands.next().is_none());
    session.into_result().unwrap()
}
