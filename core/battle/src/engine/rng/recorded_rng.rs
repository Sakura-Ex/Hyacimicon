//! 严格回放逐次核对决策步骤、单位实例、技能和随机分支。
use crate::{
    elements::Element,
    engine::PublicIds,
    model::{EventId, UnitId},
};
use serde::{de::IntoDeserializer, Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecordedDraw<Actor = EventId> {
    /// 省略时表示初始化到首个决策点之间的抽取。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    step: Option<usize>,
    /// 脚本使用公开实例号或独立的开场事件名，建场后统一绑定到内部实例。
    actor: Actor,
    action: String,
    result: RecordedResult,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::engine) enum RecordedResult {
    DamageElement {
        #[serde(deserialize_with = "deserialize_element_name")]
        element: Element,
    },
    Critical {
        target: UnitId,
        critical: bool,
    },
    RandomInteger {
        value: u32,
    },
    EffectChance {
        target: UnitId,
        success: bool,
    },
    LuckyHit {
        target: UnitId,
        lucky: bool,
    },
    UniformEnemy {
        target: UnitId,
    },
    Formation {
        target: UnitId,
    },
    TauntEnemy {
        target: UnitId,
    },
    HitRetarget {
        target: UnitId,
    },
    ReporterMark {
        target: UnitId,
    },
    ReporterDeathTarget {
        target: UnitId,
    },
    EnemySpawnDelay {
        option: usize,
    },
}

// 回放只接受字符串，避免把 {"fire": null} 这样的枚举对象当作元素名。
fn deserialize_element_name<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<Element, D::Error> {
    Element::deserialize(String::deserialize(input)?.into_deserializer())
}

impl RecordedResult {
    fn kind(&self) -> &'static str {
        match self {
            Self::DamageElement { .. } => "damage_element",
            Self::Critical { .. } => "critical",
            Self::RandomInteger { .. } => "random_integer",
            Self::EffectChance { .. } => "effect_chance",
            Self::LuckyHit { .. } => "lucky_hit",
            Self::UniformEnemy { .. } => "uniform_enemy",
            Self::Formation { .. } => "formation",
            Self::TauntEnemy { .. } => "taunt_enemy",
            Self::HitRetarget { .. } => "hit_retarget",
            Self::ReporterMark { .. } => "reporter_mark",
            Self::ReporterDeathTarget { .. } => "reporter_death_target",
            Self::EnemySpawnDelay { .. } => "enemy_spawn_delay",
        }
    }

    pub(in crate::engine) fn target(mut self) -> Option<UnitId> {
        self.target_mut().copied()
    }

    // 绑定和读取共用这份字段清单，新增随机分支时由穷尽匹配提示归类。
    fn target_mut(&mut self) -> Option<&mut UnitId> {
        match self {
            Self::EffectChance { target, .. }
            | Self::Critical { target, .. }
            | Self::LuckyHit { target, .. }
            | Self::UniformEnemy { target }
            | Self::Formation { target }
            | Self::TauntEnemy { target }
            | Self::HitRetarget { target }
            | Self::ReporterMark { target }
            | Self::ReporterDeathTarget { target } => Some(target),
            Self::DamageElement { .. }
            | Self::RandomInteger { .. }
            | Self::EnemySpawnDelay { .. } => None,
        }
    }
}

#[derive(Clone)]
pub(in crate::engine) struct RecordedRandom {
    draws: VecDeque<RecordedDraw<UnitId>>,
    /// 报错时恢复脚本中的独立来源名和公开编号。
    ids: PublicIds,
    step: Option<usize>,
    consumed: usize,
}

impl RecordedRandom {
    /// 开场事件占用内部槽位，公开实例号跳过该槽。仅在建场时转换脚本副本，
    /// 回放报告保留原始来源和目标，重召的每个实例各自匹配。
    pub(in crate::engine) fn new(draws: Vec<RecordedDraw>, ids: PublicIds) -> Result<Self, String> {
        let mut bound = VecDeque::with_capacity(draws.len());
        for (index, mut draw) in draws.into_iter().enumerate() {
            let internal = |id| {
                ids.internal(id).ok_or_else(|| {
                    format!("random outcome {index}: unit ID {id} overflows after opening event")
                })
            };
            let actor = match (draw.actor, &ids.opening) {
                (EventId::Unit(id), _) => internal(id)?,
                (EventId::Axis(name), Some((slot, id))) if name == *id => *slot,
                (source, ..) => {
                    return Err(format!(
                        "random outcome {index}: invalid random source {source:?}"
                    ))
                }
            };
            if let Some(target) = draw.result.target_mut() {
                *target = internal(*target)?;
            }
            bound.push_back(RecordedDraw {
                step: draw.step,
                actor,
                action: draw.action,
                result: draw.result,
            });
        }
        Ok(Self {
            draws: bound,
            ids,
            step: None,
            consumed: 0,
        })
    }

    /// 报错时使用脚本中的执行者身份，避免提示用户填入隐藏的内部槽位。
    pub(super) fn describe_source(&self, actor: UnitId, action: &str) -> String {
        let source = match &self.ids.opening {
            Some((slot, name)) if *slot == actor => format!("{name:?}"),
            _ => format!("{:?}", self.ids.unit(actor)),
        };
        format!("{source}/{action:?}")
    }

    fn describe_draw(&self, draw: &RecordedDraw<UnitId>) -> String {
        let mut result = draw.result;
        if let Some(target) = result.target_mut() {
            *target = self.ids.unit(*target);
        }
        format!(
            "step {:?}, {result:?} from {}",
            draw.step,
            self.describe_source(draw.actor, &draw.action)
        )
    }

    pub(in crate::engine) fn set_step(&mut self, step: usize) {
        self.step = Some(step);
    }

    /// 核对本次抽取。命中类判定还要核对已经确定的受击者。
    pub(in crate::engine) fn take(
        &mut self,
        kind: &str,
        actor: UnitId,
        action: &str,
        hit_target: Option<UnitId>,
    ) -> Result<RecordedResult, String> {
        let index = self.consumed;
        let expected = || {
            let source = self.describe_source(actor, action);
            match hit_target {
                Some(id) => format!("{kind} from {source} for {:?}", self.ids.unit(id)),
                None => format!("{kind} from {source}"),
            }
        };
        let draw = self
            .draws
            .front()
            .ok_or_else(|| format!("missing random outcome {index}: {}", expected()))?;
        if draw.step > self.step {
            return Err(format!(
                "missing random outcome {index}: {}; next record is for step {:?}",
                expected(),
                draw.step
            ));
        }
        if draw.step != self.step
            || draw.result.kind() != kind
            || draw.actor != actor
            || draw.action != action
            || hit_target.is_some_and(|target| draw.result.target() != Some(target))
        {
            return Err(format!(
                "random outcome {index} mismatch: expected {}, got {}",
                expected(),
                self.describe_draw(draw)
            ));
        }
        let draw = self
            .draws
            .pop_front()
            .ok_or("random record disappeared during consumption")?;
        self.consumed += 1;
        Ok(draw.result)
    }

    /// 每个区间结束时核对剩余记录，终局时必须全部用完。
    pub(in crate::engine) fn check_remaining(&self, terminal: bool) -> Result<(), String> {
        if let Some(next) = self.draws.front() {
            if terminal || next.step <= self.step {
                return Err(format!(
                    "unused random outcome {}: {}",
                    self.consumed,
                    self.describe_draw(next)
                ));
            }
        }
        Ok(())
    }
}
