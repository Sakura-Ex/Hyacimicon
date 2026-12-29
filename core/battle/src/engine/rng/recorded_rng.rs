//! 严格回放逐次核对决策步骤、单位实例、技能和随机分支。
use super::{EffectOrigin, TargetDraw};
use crate::{
    elements::Element,
    engine::PublicIds,
    model::{EventId, UnitId},
};
use serde::{de::IntoDeserializer, Deserialize, Serialize};
use std::sync::Arc;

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

impl TargetDraw {
    fn kind(self) -> &'static str {
        match self {
            Self::UniformEnemy => "uniform_enemy",
            Self::Formation => "formation",
            Self::TauntEnemy => "taunt_enemy",
            Self::HitRetarget => "hit_retarget",
            Self::ReporterMark => "reporter_mark",
            Self::ReporterDeathTarget => "reporter_death_target",
        }
    }
}

impl RecordedResult {
    pub(in crate::engine) fn target(mut self) -> Option<UnitId> {
        self.kind_and_target().1.copied()
    }

    // 绑定和读取共用这份字段清单，新增随机分支时由穷尽匹配提示归类。
    fn kind_and_target(&mut self) -> (&'static str, Option<&mut UnitId>) {
        match self {
            Self::DamageElement { .. } => ("damage_element", None),
            Self::Critical { target, .. } => ("critical", Some(target)),
            Self::RandomInteger { .. } => ("random_integer", None),
            Self::EffectChance { target, .. } => ("effect_chance", Some(target)),
            Self::LuckyHit { target, .. } => ("lucky_hit", Some(target)),
            Self::UniformEnemy { target } => (TargetDraw::UniformEnemy.kind(), Some(target)),
            Self::Formation { target } => (TargetDraw::Formation.kind(), Some(target)),
            Self::TauntEnemy { target } => (TargetDraw::TauntEnemy.kind(), Some(target)),
            Self::HitRetarget { target } => (TargetDraw::HitRetarget.kind(), Some(target)),
            Self::ReporterMark { target } => (TargetDraw::ReporterMark.kind(), Some(target)),
            Self::ReporterDeathTarget { target } => {
                (TargetDraw::ReporterDeathTarget.kind(), Some(target))
            }
            Self::EnemySpawnDelay { .. } => ("enemy_spawn_delay", None),
        }
    }
}

#[derive(Clone)]
pub(in crate::engine) struct RecordedRandom {
    /// 分支共享已绑定的脚本，各自从 consumed 指向的记录继续核对。
    draws: Arc<[RecordedDraw<UnitId>]>,
    /// 报错时恢复脚本中的独立来源名和公开编号。
    ids: PublicIds,
    step: Option<usize>,
    consumed: usize,
}

impl RecordedRandom {
    /// 开场事件占用内部槽位，公开实例号跳过该槽。仅在建场时转换脚本副本，
    /// 回放报告保留原始来源和目标，重召的每个实例各自匹配。
    pub(in crate::engine) fn new(draws: Vec<RecordedDraw>, ids: PublicIds) -> Result<Self, String> {
        let mut bound = Vec::with_capacity(draws.len());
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
            if let (_, Some(target)) = draw.result.kind_and_target() {
                *target = internal(*target)?;
            }
            bound.push(RecordedDraw {
                step: draw.step,
                actor,
                action: draw.action,
                result: draw.result,
            });
        }
        Ok(Self {
            draws: bound.into(),
            ids,
            step: None,
            consumed: 0,
        })
    }

    /// 报错时使用脚本中的执行者身份，避免提示用户填入隐藏的内部槽位。
    pub(super) fn describe_source(&self, actor: UnitId, action: &str) -> String {
        match &self.ids.opening {
            Some((slot, name)) if *slot == actor => format!("{name:?}/{action:?}"),
            _ => format!("{:?}/{action:?}", self.ids.unit(actor)),
        }
    }

    fn describe_draw(&self, draw: &RecordedDraw<UnitId>) -> String {
        let mut result = draw.result;
        if let (_, Some(target)) = result.kind_and_target() {
            *target = self.ids.unit(*target);
        }
        let source = self.describe_source(draw.actor, &draw.action);
        format!("step {:?}, {result:?} from {source}", draw.step)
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
        let missing = || format!("missing random outcome {index}: {}", expected());
        let draw = self.draws.get(index).ok_or_else(missing)?;
        let step = draw.step;
        if step > self.step {
            return Err(format!("{}; next record is for step {step:?}", missing()));
        }
        let mut result = draw.result;
        let (actual_kind, target) = result.kind_and_target();
        if step != self.step
            || actual_kind != kind
            || draw.actor != actor
            || draw.action != action
            || hit_target.is_some_and(|id| target.copied() != Some(id))
        {
            return Err(format!(
                "random outcome {index} mismatch: expected {}, got {}",
                expected(),
                self.describe_draw(draw)
            ));
        }
        self.consumed += 1;
        Ok(result)
    }

    /// 先核对随机分支和受击实例，再读取该次判定的成败。
    pub(super) fn roll(
        &mut self,
        kind: &str,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: UnitId,
    ) -> Result<bool, String> {
        Ok(matches!(
            self.take(kind, actor, action.label(), Some(target))?,
            RecordedResult::Critical { critical: true, .. }
                | RecordedResult::LuckyHit { lucky: true, .. }
                | RecordedResult::EffectChance { success: true, .. }
        ))
    }

    /// 唯一候选可以直接确定，其余抽取严格匹配当前候选中的实例。
    pub(super) fn target(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        candidates: &[UnitId],
        draw: TargetDraw,
    ) -> Result<UnitId, String> {
        if let [only] = candidates {
            return Ok(*only);
        }
        let kind = draw.kind();
        let action = action.label();
        let result = self.take(kind, actor, action, None)?;
        let target = result.target().ok_or("expected a recorded target result")?;
        if !candidates.contains(&target) {
            let source = self.describe_source(actor, action);
            return Err(format!(
                "illegal {kind} target {} from {source}: outside the current pool",
                self.ids.unit(target)
            ));
        }
        Ok(target)
    }

    /// 每个区间结束时核对剩余记录，终局时必须全部用完。
    pub(in crate::engine) fn check_remaining(&self, terminal: bool) -> Result<(), String> {
        let index = self.consumed;
        match self.draws.get(index) {
            Some(next) if terminal || next.step <= self.step => {
                let draw = self.describe_draw(next);
                Err(format!("unused random outcome {index}: {draw}"))
            }
            _ => Ok(()),
        }
    }
}
