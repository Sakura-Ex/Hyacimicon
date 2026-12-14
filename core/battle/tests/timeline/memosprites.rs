use crate::common::*;
use battle_core::{engine::simulate, model::*};

fn summon() -> Effect {
    Effect::SummonMemosprite {
        id: "sprite".into(),
    }
}

fn scene() -> Scenario {
    let mut owner = unit("owner", 100.);
    owner.actions = vec![action("call", vec![summon(), summon()])];
    let mut sprite = unit("sprite", 200.);
    sprite.stats.max_hp = 100.;
    sprite.initial_hp = 100.;
    sprite.actions = vec![action("strike", vec![damage(20., Target::AllEnemies)])];
    let mut s = scenario(vec![owner], vec![vec![unit("enemy", 1.)]]);
    s.max_av = 175.;
    s.mechanics.memosprites.push(Memosprite {
        owner: "owner".into(),
        unit: sprite,
        position: BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    s
}

#[test]
fn independent_axis_health_and_mode_panel() {
    let mut s = scene();
    s.mechanics.currency_wars = vec![CurrencyWarsPanel::default()];
    s.mechanics.memosprites[0].currency_wars = Some(CurrencyWarsPanel {
        damage_bonus: 0.5,
        reductions: vec![0.25],
        ..Default::default()
    });
    let e = &mut s.waves[0][0];
    e.stats.speed = 80.;
    e.actions = vec![action("aoe", vec![damage(40., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    // 100 入场，125 受击，150 首次行动。
    assert_eq!(r.units.len(), 3);
    close(state(&r, "owner").hp, 960.);
    close(state(&r, "sprite").hp, 70.);
    close(state(&r, "sprite").damage_reduction, 0.25);
    close(state(&r, "enemy").hp, 970.);
}

#[test]
fn self_dismissal_frees_slot_and_recast_starts_fresh() {
    let mut s = scene();
    s.max_av = 275.;
    s.mechanics.memosprites[0].unit.actions[0]
        .effects
        .push(Effect::DismissMemosprite {
            id: "sprite".into(),
        });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.units.len(), 4);
    for u in &r.units[2..] {
        assert!(!u.alive);
        close(u.accumulated_hp_loss, 0.);
    }
    close(state(&r, "enemy").hp, 960.);
}

#[test]
fn lethal_hit_releases_slot_only_after_revival_is_exhausted() {
    let mut s = scene();
    s.max_av = 225.;
    let e = &mut s.waves[0][0];
    e.stats.speed = 80.;
    e.actions = vec![action("aoe", vec![damage(120., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.units.len(), 4);
    assert!(!r.units[2].alive);
    close(r.units[3].hp, 100.);
    close(state(&r, "enemy").hp, 1000.);
    s.mechanics.memosprites[0].unit.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.units.len(), 3);
    close(r.units[2].hp, 50.);
    close(state(&r, "enemy").hp, 960.);
}

#[test]
fn owner_death_policy_is_explicit() {
    let mut s = scene();
    s.allies[0].initial_hp = 10.;
    s.allies.push(unit("other", 1.));
    s.mechanics.memosprites[0].position = BattlePosition::Support;
    let e = &mut s.waves[0][0];
    e.stats.speed = 80.;
    e.actions = vec![action("aoe", vec![damage(20., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, "sprite").alive);
    s.mechanics.memosprites[0].dismiss_on_owner_death = false;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "sprite").hp, 100.);
    close(state(&r, "enemy").hp, 980.);
}

#[test]
fn sprite_can_bind_friendly_target_and_owner_can_recall_before_turn() {
    let mut s = scene();
    s.allies[0].initial_hp = 500.;
    s.mechanics
        .ally_target_actions
        .insert("sprite".into(), ["aid".into()].into());
    s.mechanics.memosprites[0].unit.actions = vec![action(
        "aid",
        vec![Effect::Energy {
            amount: 10.,
            target: Target::AbilityTarget,
        }],
    )];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "owner").energy, 10.);
    s.allies[0].actions[0]
        .effects
        .push(Effect::DismissMemosprite {
            id: "sprite".into(),
        });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "owner").energy, 0.);
    assert!(!state(&r, "sprite").alive);
}

#[test]
fn reentry_registers_a_fresh_ultimate_candidate() {
    let mut s = scene();
    s.max_av = 215.;
    let u = &mut s.mechanics.memosprites[0].unit;
    u.initial_energy = 100.;
    u.actions[0].kind = ActionKind::Ultimate;
    u.actions[0].energy_cost = 100.;
    u.actions[0].effects.push(Effect::DismissMemosprite {
        id: "sprite".into(),
    });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.units.len(), 4);
    close(state(&r, "enemy").hp, 960.);
}

#[test]
fn stepped_reentry_after_hidden_event_and_queue_refill_keeps_public_indices() {
    use battle_core::{
        decision::DecisionPoint,
        engine::{BattleSession, BattleStep},
    };
    let mut s = scene();
    s.max_av = 275.;
    s.waves[0][0].initial_hp = 20.;
    s.waves[0].push(unit("reserve", 1.));
    s.mechanics.queue_capacity = Some(1);
    let mut opening = action("start", vec![damage(1., Target::AllEnemies)]);
    opening.kind = ActionKind::FollowUp;
    s.mechanics.opening_battle_event = Some(OpeningBattleEvent {
        id: "hidden".into(),
        stats: unit("event", 1.).stats,
        action: opening,
    });
    s.mechanics.memosprites[0].unit.actions[0]
        .effects
        .push(Effect::DismissMemosprite {
            id: "sprite".into(),
        });
    let mut battle = BattleSession::new(&s, 42).unwrap();
    let mut turns = vec![];
    while let BattleStep::Decision(d) = battle.advance().unwrap() {
        if d.point == DecisionPoint::NormalTurn {
            let i = d.legal[0].actor;
            turns.push(i);
            let id = &d.observation.units[i].id;
            assert_eq!(id, if i == 0 { "owner" } else { "sprite" });
            assert_eq!(
                d.observation
                    .axis
                    .iter()
                    .filter(|a| a.id == "sprite")
                    .count(),
                usize::from(i != 0)
            );
        }
        let (id, choice) = (d.id, d.legal.first().cloned());
        battle.submit(id, choice).unwrap();
    }
    assert_eq!(turns, [0, 2, 0, 4]);
    close(state(&battle.into_result().unwrap(), "reserve").hp, 980.);
}

#[test]
fn wave_change_preserves_sprite_axis() {
    let mut s = scene();
    s.max_av = 225.;
    s.waves[0][0].initial_hp = 10.;
    s.waves.push(vec![unit("next", 1.)]);
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.units.len(), 4);
    close(state(&r, "next").hp, 980.);
}

#[test]
fn reject_conflicting_slot_future_enemy_id_and_wrong_caster() {
    let mut s = scene();
    s.mechanics.memosprites[0].position = BattlePosition::Line {
        row: BattleRow::Front,
        slot: 0,
    };
    assert!(simulate(&s, 42).unwrap_err().contains("position"));
    let mut s = scene();
    s.waves.push(vec![unit("sprite", 1.)]);
    assert!(simulate(&s, 42).unwrap_err().contains("duplicate"));
    let mut s = scene();
    s.waves[0][0].stats.speed = 110.;
    s.waves[0][0].actions = vec![action("wrong", vec![summon()])];
    assert!(simulate(&s, 42).unwrap_err().contains("invalid owner"));
}
