//! S2 进阶装备的战斗效果。装备静态词条由开战面板提供。
use crate::{
    expression::Expression,
    model::{BattleEvent, Effect, Scenario, Target, Trigger, UnitId},
    modifiers::{
        CurrencyWarsProperty as CW, ModifierDefinition, Property, PropertyChange, StackMode,
    },
};

impl Scenario {
    /// 反重力皮靴（items-009）。每个自然回合开始时叠一层。
    pub fn add_anti_gravity_boots(&mut self, owner: UnitId) -> Result<(), String> {
        if !self.mechanics.base_speed.contains_key(&owner) {
            return Err(format!("missing base_speed for {owner:?}"));
        }
        self.add_speed_equipment(
            owner,
            "items-009",
            BattleEvent::TurnStart,
            &[(Property::SpeedAddedRatio, 0.12)],
        )
    }

    /// 光速螺旋桨（items-015）。按持有者总速度计算当前站位的强度增幅。
    pub fn add_light_speed_propeller(&mut self, owner: UnitId) -> Result<(), String> {
        self.add_speed_equipment(
            owner,
            "items-015",
            BattleEvent::BattleStart,
            &[
                (Property::CurrencyWars(CW::FrontStrengthPerTenSpeed), 0.02),
                (Property::CurrencyWars(CW::BackStrengthPerTenSpeed), 0.01),
            ],
        )
    }

    fn add_speed_equipment(
        &mut self,
        owner: UnitId,
        item: &str,
        event: BattleEvent,
        parts: &[(Property, f64)],
    ) -> Result<(), String> {
        if self.mechanics.currency_wars.len() != self.allies.len()
            || !self.is_participant(owner.index())
        {
            return Err(format!("missing currency_wars ally {owner:?}"));
        }
        // 同一种装备共用定义。监听按装备份数登记，层数由施加者分别持有。
        let id = format!("cw/{item}");
        let definition = ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: u32::MAX,
            lifetime: None,
            properties: parts
                .iter()
                .map(|&(property, value)| PropertyChange {
                    property,
                    value: Expression::Constant { value },
                })
                .collect(),
        };
        let shared = self.mechanics.modifier_definitions.get(&id) == Some(&definition)
            && !self.mechanics.status_rules.contains_key(&id);
        if !shared {
            self.mechanics
                .register_modifier(&id, definition, None)
                .map_err(|id| format!("modifier id already used: {id}"))?;
        }
        self.mechanics.register_trigger(Trigger {
            owner: owner.into(),
            event,
            subject: (event == BattleEvent::TurnStart).then_some(owner.into()),
            action: None,
            uses: 0,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::AddModifier {
                id,
                target: Target::SelfUnit,
                stacks: Expression::Constant { value: 1.0 },
            }],
        });
        Ok(())
    }
}
