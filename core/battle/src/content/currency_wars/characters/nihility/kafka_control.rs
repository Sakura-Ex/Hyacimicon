//! 4.8.0 S2 TurnBasedGameData@1d1c113d0，GridFightFrontSkill 1005029901–03 与 PC_Insert_Phase02。
use crate::{
    content::prelude::*,
    elements::Element,
    modifiers::{Lifetime, ModifierDefinition, StackMode, TickUnit},
};

/// 卡芙卡互妨。
pub(crate) const MIND_CONTROL: ModifierKey = ModifierKey::new("kafka.mind_control");
/// 卡芙卡自妨。
pub(crate) const MIND_BOMB: ModifierKey = ModifierKey::new("kafka.mind_bomb");
/// 互妨动作沿用状态的回放名称，动作和状态分别注册。
const CONTROL_ATTACK: ActionKey = ActionKey::new(MIND_CONTROL.name());

/// 注册持续两回合的支配状态和各星级伤害与引爆倍率。
pub(super) fn register(scene: &mut CharacterSetup<'_>, stars: u8) -> Result<(), String> {
    let (damage, detonation) = match stars {
        1 => (8., 4.),
        2 => (10., 5.),
        3 => (80., 10.),
        _ => return Err("Kafka control requires 1 to 3 stars".into()),
    };
    let states = [
        (MIND_CONTROL, StatusKind::Control),
        (MIND_BOMB, StatusKind::Debuff),
    ];
    for (id, kind) in states {
        scene
            .register_modifier(
                id.name(),
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceGlobal,
                    max_stacks: 1,
                    lifetime: Some(Lifetime {
                        event: BattleEvent::TurnEnd,
                        unit: TickUnit::Owner,
                        ticks: 2,
                    }),
                    properties: vec![],
                },
                Some(StatusRule {
                    kind,
                    dispellable: true,
                    chance: None,
                }),
            )
            .map_err(|_| "conflicting mind control rules")?;
    }
    scene.register_mind_control(
        MIND_CONTROL,
        MIND_BOMB,
        Action {
            id: CONTROL_ATTACK.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 0.,
            effects: vec![
                Effect::InstantDot {
                    element: Element::Thunder,
                    ratio: damage,
                    target: Target::AbilityTarget,
                },
                Effect::Detonate {
                    ratio: detonation,
                    element: None,
                    target: Target::AbilityTarget,
                },
            ],
        },
    )
}

impl Mechanics {
    /// 用 S2 怪物模板配置一个敌方实例的支配规则。重配时替换该实例的旧分类和段数。
    ///
    /// `instance` 指向本场某一波的具体敌人。同模板敌人分别登记。
    /// `monster_id` 与 `unique_id` 分别对应 MonsterID 和 MonsterUniqueID。
    /// 缺少魅惑技能时传入 `None`，有魅惑技能时传入实际伤害段数。
    /// 临时免疫和行动限制由战斗在每次补控时判断。
    pub fn configure_kafka_enemy(
        &mut self,
        instance: UnitId,
        monster_id: u32,
        unique_id: u32,
        rank: u8,
        charm_hits: Option<std::num::NonZeroU8>,
    ) {
        self.mind_control_excluded.remove(&instance);
        self.mind_control_resistant.remove(&instance);
        self.mind_control_hits.remove(&instance);
        self.mind_control_fallback.remove(&instance);
        if monster_id == 3012033 {
            self.mind_control_excluded.insert(instance);
            return;
        }
        if let Some(hits) = charm_hits.filter(|_| rank < 4) {
            self.mind_control_hits.insert(instance, hits.get());
        } else {
            self.mind_control_resistant.insert(instance);
        }

        // 初选与补控共用同一组自妨候补。4.8 新增唯一编号 300303 至 300305。
        if matches!(unique_id, 401207 | 801204 | 300201 | 300303..=300305)
            || matches!(
                monster_id,
                201301100
                    | 401301000
                    | 403302000
                    | 803302000
                    | 202206020
                    | 201201010
                    | 405201000
                    | 405301000
                    | 402301000
                    | 403303000
                    | 401203000
                    | 403205000
            )
        {
            self.mind_control_fallback.insert(instance);
        }
    }
}
