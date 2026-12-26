//! 公开场景和合成负载。构造与解析都在测量区间外。
use battle_core::{
    diagnostics::ScenarioFile,
    expression::Expression,
    model::*,
    modifiers::{CurrencyWarsProperty, ModifierDefinition, Property, PropertyChange, StackMode},
};

pub fn scenes() -> [(&'static str, Scenario, u32); 5] {
    let parse = |bytes: &[u8]| ScenarioFile::from_slice(bytes).unwrap().battle;
    let duel = parse(include_bytes!("../duel.json"));
    let team = parse(include_bytes!("../team-waves.json"));
    let mut idle = team.clone();
    idle.mechanics.triggers =
        vec![Trigger::new(idle.allies[0].id, BattleEvent::BeforeBurnDamage, vec![]); 128];
    [
        ("stress", stress(duel.clone()), 32),
        ("duel", duel, 4096),
        ("team-waves", team, 1024),
        ("team-waves-128-idle", idle, 1024),
        (
            "anaxa",
            parse(include_bytes!("../anaxa-s2-full-battle.json")),
            256,
        ),
    ]
}

/// 固定行动值窗口内反复触发召唤、群攻、幸运一击和叠层，避免某次暴击提前清场。
fn stress(mut input: Scenario) -> Scenario {
    input.max_av = 450.;
    input.max_actions = 1000;
    let ally = input.allies.remove(0);
    let enemy = input.waves[0].remove(0);
    let rules = &mut input.mechanics;
    for i in 0..8 {
        let mut unit = ally.clone();
        unit.id = UnitId(i);
        unit.stats.max_hp = 100_000.;
        unit.initial_hp = unit.stats.max_hp;
        unit.stats.speed += i as f64;
        unit.actions[0].effects = vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.5,
            flat: 0.,
            hits: 3,
            can_crit: true,
            target: Target::AllEnemies,
        }];
        let row = if i < 4 {
            BattleRow::Front
        } else {
            BattleRow::Back
        };
        rules
            .ally_positions
            .push(BattlePosition::Line { row, slot: i % 4 });
        rules.currency_wars.push(CurrencyWarsPanel {
            row,
            ..Default::default()
        });
        if i < 2 {
            let mut action = unit.actions[0].clone();
            action.id = "strike".into();
            action.kind = ActionKind::FollowUp;
            action.sp_gain = 0;
            action.energy_gain = 0.;
            rules.traditional_summons.push(TraditionalSummon {
                id: format!("summon-{i}"),
                owner: unit.id,
                speed: 90.,
                action,
            });
        }
        let mut stack = Trigger::new(unit.id, BattleEvent::AfterAttack, vec![buff("stacks")]);
        stack.subject = Some(unit.id.into());
        rules.register_trigger(stack);
        input.allies.push(unit);
    }
    for i in 8..13 {
        let mut target = enemy.clone();
        target.id = UnitId(i);
        target.stats.max_hp = 1_000_000.;
        target.initial_hp = target.stats.max_hp;
        input.waves[0].push(target);
    }
    let mut opening = Vec::new();
    for id in ["stacks", "aura-1", "aura-2", "aura-3", "aura-4"] {
        rules.modifier_definitions.insert(
            id.into(),
            ModifierDefinition {
                stack_mode: StackMode::AddBySource,
                max_stacks: 10,
                lifetime: None,
                properties: vec![PropertyChange {
                    property: Property::CurrencyWars(CurrencyWarsProperty::DamageBonus),
                    value: Expression::Constant { value: 0.01 },
                }],
            },
        );
        opening.push(buff(id));
    }
    rules.register_trigger(Trigger::new(UnitId(0), BattleEvent::BattleStart, opening));
    input
}

fn buff(id: &str) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target: Target::AllAllies,
        stacks: Expression::Constant { value: 1. },
    }
}
