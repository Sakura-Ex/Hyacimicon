//! 光锥使用同名字段，初值取决于本场叠影和队伍。
use super::*;

variables! {
    pub(super) Variables(rank: u8, allies: usize) {
        count = f64::from(rank) * allies as f64;
    }
}

pub(super) fn install(setup: &mut UnitSetup<'_>, rank: u8) -> Result<(), String> {
    assert_eq!(setup.identity(), HERO);
    assert!(!setup.unit().actions.is_empty());
    let allies = setup.team().filter(|m| m.path == HERO.path).count();
    let vars = Variables::bind(setup, rank, allies)?;
    let id = setup.register_modifier(
        "bonus",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::DamageBonus,
                value: Expression::Constant { value: 0.2 },
            }],
        },
        None,
    )?;
    setup.add_trigger_at(
        priority::EnterBattle::CharacterBuff as i32,
        Trigger::new(
            "",
            BattleEvent::BattleStart,
            vec![
                Effect::DynamicEnergy {
                    amount: vars.count.read(),
                    target: Target::SelfUnit,
                },
                Effect::AddModifier {
                    id,
                    stacks: Expression::Constant { value: 1. },
                    target: Target::SelfUnit,
                },
            ],
        ),
    )
}
