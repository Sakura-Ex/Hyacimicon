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
mod jiaoqiu;
mod jingliu;
mod kafka;
mod lineup;
mod luocha;
mod permansor_terrae;
mod phainon;
mod pom_pom;
mod rappa;
#[cfg(feature = "diagnostics")]
mod reporter_photos;
mod serval;
mod silver_wolf_999;
mod speed;
mod starskiff;
mod tribbie;
mod xueyi;
mod yao_guang;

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
    #[cfg(feature = "diagnostics")]
    let mut session = BattleSession::with_trace(s, 42, true).unwrap();
    #[cfg(not(feature = "diagnostics"))]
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
        if d.legal.len() == 1
            && !d.observation.units[d.legal[0].actor].ally
            && d.point == DecisionPoint::NormalTurn
        {
            let op = d.legal[0].clone();
            session.submit(id, Some(op)).unwrap();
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

fn elation_scene(
    party: Vec<(battle_core::model::Unit, battle_core::model::BattleRow)>,
    foes: usize,
    base: bool,
) -> battle_core::model::Scenario {
    use battle_core::elements::Element;
    let mut s = quantum_scene(party, foes);
    if base {
        s.mechanics.currency_wars.clear();
    }
    s.ally_skill_points.initial = 3;
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id.clone(), u.stats.speed);
        s.mechanics.base_attack.insert(u.id.clone(), u.stats.attack);
    }
    for profile in s.mechanics.element_profiles.values_mut() {
        for element in [Element::Imaginary, Element::Physical] {
            profile.damage_bonus.insert(element, 0.);
            profile.resistance.insert(element, 0.);
        }
    }
    s
}
fn elation_team(speed: f64) -> battle_core::model::TeamBuild {
    use battle_core::model::*;
    TeamBuild {
        moment: Some(AhaMoment {
            speed,
            base_damage: 100.,
            ..Default::default()
        }),
        ..Default::default()
    }
}
fn elation_build(owner: &str, id: u32) -> battle_core::model::CharacterBuild {
    use battle_core::model::*;
    let mut b = CharacterBuild::new(owner, id);
    b.initial_energy = Some(0.);
    b.traces = Traces {
        b1: false,
        b2: false,
        b3: false,
    };
    b.levels = SkillLevels {
        basic: 6,
        skill: 10,
        ultimate: 10,
        talent: 10,
        elation: 10,
        ..Default::default()
    };
    b
}
