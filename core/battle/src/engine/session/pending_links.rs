//! 主体复活时，角色联动应舍弃部位尚未结算的伤害。
use super::{BattleSession, BattleStep, Mode};
use crate::{
    diagnostics::ScenarioFile,
    expression::Expression,
    model::{links::*, *},
    modifiers::{ModifierDefinition, StackMode},
};
use std::any::Any;

#[derive(Default, Clone)]
struct Records(Vec<(UnitId, f64)>);

impl Registry for Records {
    fn fork(&self) -> Box<dyn Registry> {
        Box::new(self.clone())
    }
    fn state(&self) -> &dyn Any {
        self
    }
    fn state_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn query(&self, query: &mut Query<'_>) {
        if let Query::Hit(UnitId(0), "basic", _, _, index) = query {
            **index = Some(0);
        }
    }
    fn notify(&mut self, notice: Notice<'_>) {
        if let Notice::Record(0, target, amount) = notice {
            self.0.push((target, amount));
        }
    }
    fn enter(&mut self, _: UnitId, _: UnitId) -> Option<OnEnter> {
        None
    }
    fn dispatch(&self) -> Dispatch {
        |_, _| Ok(())
    }
}

fn records(s: &Scenario) -> Vec<(UnitId, f64)> {
    let mut session = BattleSession::new(s, 0).unwrap();
    let Mode::Standard(core) = &mut session.inner else {
        panic!("需要普通伤害公式")
    };
    core.state.companions = Links::new(Records::default());
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let (id, choice) = (d.id, d.legal.first().cloned());
        session.submit(id, choice).unwrap();
    }
    let Mode::Standard(core) = session.inner else {
        unreachable!()
    };
    core.state.companions.state::<Records>().unwrap().0.clone()
}

#[test]
fn cancelled_part_damage_never_reaches_the_link() {
    let mut s = ScenarioFile::from_slice(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/examples/duel.json"
    )))
    .unwrap()
    .battle;
    let (owner, part) = (UnitId(1), UnitId(2));
    let mut reserve = s.waves[0][0].clone();
    reserve.id = part;
    s.waves[0].push(reserve);
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.max_actions = 1;
    s.allies[0].actions[0].effects = vec![Effect::Damage {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 10.,
        hits: 1,
        can_crit: false,
        target: Target::AllEnemies,
    }];
    let m = &mut s.mechanics;
    m.enemy_reserves.insert(part, owner);
    m.shared_hp_reserves.insert(part);
    m.modifier_definitions.insert(
        "share".into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![],
        },
    );
    m.damage_shares.insert("share".into(), 0.5);
    m.register_trigger(Trigger::new(
        owner,
        BattleEvent::BattleStart,
        vec![
            Effect::SummonEnemyAt {
                reserve: 0,
                position: EnemyPlacement::BeforeCaster,
                inherit_hp: false,
                delay_ratio: 1.,
            },
            Effect::AddModifier {
                id: "share".into(),
                stacks: Expression::Constant { value: 1. },
                target: Target::AllAllies,
            },
        ],
    ));
    // 对照组确保联动确实接收原目标分摊后的伤害。
    assert_eq!(records(&s), [(part, 5.), (owner, 10.)]);
    s.mechanics.register_trigger(Trigger::new(
        owner,
        BattleEvent::BeforeBeingAttacked,
        vec![Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 1. },
            minimum_hp: 0.,
            target: Target::EventTarget,
        }],
    ));
    assert_eq!(records(&s), []);
}
