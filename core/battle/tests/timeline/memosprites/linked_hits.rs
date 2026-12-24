//! 合成场景检查弹射两段之间的忆灵状态变化。
use super::*;
use battle_core::expression::TargetContextField;

fn linked_scene(mode: StatusLinkMode, property: Property, value: f64) -> Scenario {
    let mut s = scene();
    s.max_av = 130.;
    let buff = stat_bonus(&mut s, "link", property, value);
    s.mechanics
        .memosprite_status_links
        .push(MemospriteStatusLink {
            memosprite: "sprite".into(),
            modifier: "link".into(),
            direction: StatusLinkDirection::SpriteToOwner,
            mode,
        });
    s.mechanics.triggers.push(Trigger {
        owner: "sprite".into(),
        event: BattleEvent::MemospriteEnter,
        subject: Some("sprite".into()),
        action: None,
        uses: 1,
        effects: vec![buff],
        expires_on: None,
        duration: 0,
    });
    s
}

#[test]
fn kill_recall_removes_shared_bonus_before_next_bounce_but_keeps_copy() {
    for (mode, remaining) in [(StatusLinkMode::Shared, 985.), (StatusLinkMode::Copy, 970.)] {
        let mut s = linked_scene(mode, Property::DamageBonus, 1.);
        s.waves[0][0].initial_hp = 15.;
        s.waves[0].push(unit("other", 1.));
        s.mechanics.triggers.push(Trigger {
            owner: "owner".into(),
            event: BattleEvent::Kill,
            subject: Some("owner".into()),
            action: None,
            uses: 1,
            effects: vec![Effect::DismissMemosprite {
                id: "sprite".into(),
            }],
            expires_on: None,
            duration: 0,
        });
        s.allies[0].actions[0].effects = vec![
            summon(),
            Effect::DynamicBounce {
                selection: battle_core::model::BounceSelection::BoundFirst,
                hits: battle_core::expression::Expression::Constant { value: 3. },
                repeat_factor: 0.5,
                effects: vec![Effect::DynamicDamage {
                    scale: Scale::Attack,
                    ratio: Expression::TargetContext {
                        field: TargetContextField::RepeatFactor,
                    },
                    flat: Expression::Constant { value: 0. },
                    hits: 1,
                    can_crit: false,
                    target: Target::ContextTarget,
                }],
            },
        ];
        let r = simulate(&s, 42).unwrap();
        // 首段增伤后 20 点击杀。剩余敌人承受 10 + 5，保留复制增益时承受 20 + 10。
        assert!(!state(&r, "enemy").alive);
        assert!(!state(&r, "sprite").alive);
        close(state(&r, "other").hp, remaining);
    }
}

#[test]
fn lethal_first_bounce_drops_shared_guard_only_after_revival_is_exhausted() {
    let mut s = linked_scene(StatusLinkMode::Shared, Property::DamageReduction, 0.5);
    s.mechanics.memosprites[0].unit.initial_hp = 15.;
    let enemy = &mut s.waves[0][0];
    enemy.stats.speed = 80.;
    enemy.actions = vec![action(
        "bounce",
        vec![Effect::DynamicBounce {
            selection: battle_core::model::BounceSelection::BoundFirst,
            hits: battle_core::expression::Expression::Constant { value: 2. },
            repeat_factor: 1.,
            effects: vec![damage(40., Target::ContextTarget)],
        }],
    )];
    let r = simulate(&s, 42).unwrap();
    // 首段击倒忆灵，第二段只剩主人可选，减伤已移除。
    assert!(!state(&r, "sprite").alive);
    close(state(&r, "owner").hp, 960.);

    s.mechanics.memosprites[0].unit.revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.,
        av_penalty: 0.,
    });
    let r = simulate(&s, 42).unwrap();
    let owner = state(&r, "owner");
    let sprite = state(&r, "sprite");
    assert!(sprite.alive);
    assert_eq!(sprite.revivals_left, 0);
    close(owner.damage_reduction, 0.5);
    // 即时复活后两人都有减伤，第二段无论抽到谁都只扣 20。
    close(
        owner.accumulated_hp_loss + sprite.accumulated_hp_loss,
        15. + 20.,
    );
}
