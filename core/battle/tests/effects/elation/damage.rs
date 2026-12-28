//! 借用面板时，直接命中和收尾附伤沿用同一条运行时命中流程。
use super::*;
use battle_core::elements::{Element, ElementProfile};

fn borrowed(source: Target, additional: bool) -> Effect {
    Effect::ElationDamageBy {
        source,
        target: Target::AllEnemies,
        element: Element::Fire,
        ratio: 1.,
        additional,
    }
}

fn attack() -> Scenario {
    let mut s = stage();
    s.waves[0][0].stats.speed = 1.;
    s.allies[1].stats.speed = 200.;
    s.allies[0].stats.crit_rate = 1.;
    s.mechanics
        .aha_moment
        .as_mut()
        .unwrap()
        .elation
        .insert(HOLDER, 0.3);
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
    ];
    s.mechanics.element_profiles.insert(
        FOE,
        ElementProfile {
            damage_bonus: Default::default(),
            resistance: [(Element::Fire, 0.)].into(),
        },
    );
    // 普通属性表没有火增伤。攻击者使用借入的暴击率、欢愉度和 20 点好活。
    s.allies[1].actions[0] = action(
        "borrow",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Slot {
                    row: BattleRow::Front,
                    slot: 0,
                },
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![borrowed(Target::ContextTarget, false)],
        }],
    );
    for owner in [HOLDER, ALLY] {
        s.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::DamageResolved,
            vec![Effect::Conditional {
                condition: Condition::EventFlag {
                    flag: EventFlag::SourceIsSelf,
                },
                then_effects: vec![Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                }],
                else_effects: vec![],
            }],
        ));
    }
    s
}

#[test]
fn direct_hit_uses_the_lender_panel_but_credits_the_caster() {
    let s = attack();
    let r = simulate(&s, 41).unwrap();
    // 100 × (1 + 5 × 20 / 260) × 1.3 × 2 = 360。
    close(state(&r, FOE).hp, 640.);
    close(state(&r, ALLY).energy, 1.);
    close(state(&r, HOLDER).energy, 0.);
}

#[test]
fn revival_during_preview_cancels_the_borrowed_hit() {
    let mut s = attack();
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.register_trigger(Trigger::new(
        FOE,
        BattleEvent::BeforeDamage,
        vec![
            record(
                "preview",
                Expression::Event {
                    field: EventValue::HitIndex,
                },
            ),
            Effect::SetHpFraction {
                fraction: 0.,
                target: Target::SelfUnit,
            },
        ],
    ));
    let r = simulate(&s, 41).unwrap();
    close(state(&r, FOE).dynamic_values[&"preview".into()], 1.);
    close(state(&r, FOE).hp, 500.);
    close(state(&r, ALLY).energy, 0.);
}

fn two_enemies() -> Scenario {
    let mut s = attack();
    let mut other = s.waves[0][0].clone();
    other.id = UnitId(3);
    s.waves[0].push(other);

    s.mechanics
        .element_profiles
        .insert(UnitId(3), s.mechanics.element_profiles[&FOE].clone());
    s.mechanics.element_profiles.insert(
        ALLY,
        ElementProfile {
            damage_bonus: [(Element::Fire, 0.)].into(),
            resistance: Default::default(),
        },
    );
    s
}

fn share_with_first(s: &mut Scenario) {
    let share = timed_status(s, "link", StatusKind::Buff, 1, &[], None, Target::AllAllies).unwrap();
    s.mechanics
        .damage_shares
        .insert("cw/status/link".into(), 0.5);
    s.mechanics
        .register_trigger(Trigger::new(FOE, BattleEvent::BattleStart, vec![share]));
}

#[test]
fn borrowed_critical_hit_uses_each_recipients_vulnerability() {
    let mut s = two_enemies();
    share_with_first(&mut s);
    s.waves[0][1].stats.vulnerability = 0.5;
    let r = simulate(&s, 41).unwrap();
    // 护卫承受自己受到的 360 和另一人的 180。另一人只在自己的份额上结算 50% 易伤。
    close(state(&r, FOE).hp, 460.);
    close(state(&r, UnitId(3)).hp, 730.);
}

fn add_follow_up(s: &mut Scenario) {
    s.mechanics.register_trigger(Trigger {
        subject: Some(ALLY.into()),
        ..Trigger::new(
            HOLDER,
            BattleEvent::AfterAttack,
            vec![borrowed(Target::EventSource, true)],
        )
    });
}

#[test]
fn the_frozen_addition_shares_one_damage_batch() {
    let mut s = two_enemies();
    share_with_first(&mut s);
    s.waves[0][0].initial_hp = 50.;
    s.allies[1].actions[0] = action("sweep", vec![damage(5., Target::AllEnemies)]);
    add_follow_up(&mut s);
    let r = simulate(&s, 41).unwrap();
    // 护卫在收尾附伤的首个落点受到致命伤，同段第二人的份额已在退场前固定。
    close(state(&r, FOE).hp, 0.);
    close(state(&r, UnitId(3)).hp, 947.5);
}

#[test]
fn an_event_source_addition_uses_the_frozen_hit_list_only_once() {
    let mut s = two_enemies();
    s.waves[0][0].initial_hp = 900.;
    s.allies[1].actions[0] = action("two", vec![damage(5., Target::EnemyLowestHp); 2]);
    add_follow_up(&mut s);
    let r = simulate(&s, 41).unwrap();
    // 两次直接伤害合计 10。追加一次攻击者的 100 点欢愉伤害，旁观者不参与。
    close(state(&r, FOE).hp, 790.);
    close(state(&r, UnitId(3)).hp, 1000.);
    close(state(&r, ALLY).energy, 3.);
    close(state(&r, HOLDER).energy, 0.);
}
