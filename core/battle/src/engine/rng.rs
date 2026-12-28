//! 固定种子随机流与严格回放。选人记录按抽取时的合法实例集合核对。
#[cfg(feature = "diagnostics")]
pub(super) mod recorded_rng;

use super::{finite, Attribute, DamageFormula, Element, State};
use crate::model::UnitId;
use rand_chacha::ChaCha8Rng;
use rand_core::{RngCore, SeedableRng};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TargetDraw {
    UniformEnemy,
    Formation,
    TauntEnemy,
    HitRetarget,
    ReporterMark,
    ReporterDeathTarget,
}

impl TargetDraw {
    fn is_reporter(self) -> bool {
        matches!(self, Self::ReporterMark | Self::ReporterDeathTarget)
    }

    #[cfg(feature = "diagnostics")]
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

/// 用种子和用途域派生一条独立 ChaCha8 随机流。
pub(super) fn stream(seed: u64, domain: &[u8]) -> ChaCha8Rng {
    let mut hash = Sha256::new();
    // 保留随机流派生域，保证既有种子的回放结果一致。
    hash.update(b"hcwa-battle-core/rng/v1\0");
    hash.update(domain);
    hash.update(seed.to_le_bytes());
    ChaCha8Rng::from_seed(hash.finalize().into())
}
/// 消耗随机流生成零到一之间、包含零的均匀值。
fn uniform(rng: &mut ChaCha8Rng) -> f64 {
    ((rng.next_u64() >> 11) as f64) * (1.0 / 9_007_199_254_740_992.0)
}

/// 单次计算仅借用所需的随机源与严格回放游标。
pub(super) struct HitRng<'r> {
    pub(super) criticals: &'r mut ChaCha8Rng,
    pub(super) lucky_hits: &'r mut Option<ChaCha8Rng>,
    #[cfg(feature = "diagnostics")]
    pub(super) recorded_random: &'r mut Option<super::recorded_rng::RecordedRandom>,
}
impl HitRng<'_> {
    pub(super) fn roll_lucky_hit(
        &mut self,
        _actor: UnitId,
        _action: crate::engine::EffectOrigin<'_>,
        _victim: UnitId,
        rate: f64,
    ) -> Result<bool, String> {
        if rate <= 0.0 || rate >= 1.0 {
            return Ok(rate >= 1.0);
        }
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = self.recorded_random.as_mut() {
            let result = recorded.take("lucky_hit", _actor, _action.label(), Some(_victim))?;
            return Ok(matches!(
                result,
                super::recorded_rng::RecordedResult::LuckyHit { lucky: true, .. }
            ));
        }

        let rng = self
            .lucky_hits
            .as_mut()
            .expect("currency wars initializes its lucky stream");
        Ok(uniform(rng) < rate)
    }

    pub(super) fn roll_critical(
        &mut self,
        _actor: UnitId,
        _action: crate::engine::EffectOrigin<'_>,
        _victim: UnitId,
        rate: f64,
    ) -> Result<bool, String> {
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = self.recorded_random.as_mut() {
            let rate = finite(rate, "recorded critical rate")?;
            if rate <= 0.0 || rate >= 1.0 {
                return Ok(rate >= 1.0);
            }
            let result = recorded.take("critical", _actor, _action.label(), Some(_victim))?;
            return Ok(matches!(
                result,
                super::recorded_rng::RecordedResult::Critical { critical: true, .. }
            ));
        }
        Ok(uniform(self.criticals) < rate)
    }
}
impl<F: DamageFormula> State<'_, F> {
    /// 每次随机元素伤害段抽取一次，段内所有受击者共享该元素。
    pub(super) fn draw_damage_element(
        &mut self,
        _actor: UnitId,
        _action: crate::engine::EffectOrigin<'_>,
    ) -> Result<Element, String> {
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = self.recorded_random.as_mut() {
            let result = recorded.take("damage_element", _actor, _action.label(), None)?;
            let recorded_rng::RecordedResult::DamageElement { element } = result else {
                return Err("expected recorded damage element".into());
            };
            return Ok(element);
        }
        Ok(Element::ALL[(uniform(&mut self.elements) * Element::ALL.len() as f64) as usize])
    }

    /// 从效果随机流等概率取闭区间整数。拒绝不能平分的尾段，避免取模偏差。
    pub(super) fn draw_effect_integer(
        &mut self,
        _actor: UnitId,
        _action: crate::engine::EffectOrigin<'_>,
        min: u32,
        max: u32,
    ) -> Result<u32, String> {
        if min > max {
            return Err("random integer requires min <= max".into());
        }
        if min == max {
            return Ok(min);
        }
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = self.recorded_random.as_mut() {
            let result = recorded.take("random_integer", _actor, _action.label(), None)?;
            let super::recorded_rng::RecordedResult::RandomInteger { value } = result else {
                return Err("expected recorded random integer".into());
            };
            if !(min..=max).contains(&value) {
                return Err(format!("recorded integer {value} outside {min}..={max}"));
            }
            return Ok(value);
        }
        let width = u64::from(max - min) + 1;
        let domain = 1_u64 << 32;
        let limit = domain - domain % width;
        loop {
            let value = u64::from(self.effect_chances.next_u32());
            if value < limit {
                return Ok(min + (value % width) as u32);
            }
        }
    }

    /// 概率为零或一时保留随机流位置。
    pub(super) fn roll_effect(
        &mut self,
        _actor: UnitId,
        _action: crate::engine::EffectOrigin<'_>,
        _target: UnitId,
        rate: f64,
    ) -> Result<bool, String> {
        if rate <= 0.0 || rate >= 1.0 {
            return Ok(rate >= 1.0);
        }
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = self.recorded_random.as_mut() {
            let result = recorded.take("effect_chance", _actor, _action.label(), Some(_target))?;
            return Ok(matches!(
                result,
                super::recorded_rng::RecordedResult::EffectChance { success: true, .. }
            ));
        }
        Ok(uniform(&mut self.effect_chances) < rate)
    }

    /// 从配置中抽取入场延迟，回放时核对此次入场实例和选项。
    pub(super) fn draw_enemy_spawn_delay(
        &mut self,
        _actor: UnitId,
        options: usize,
    ) -> Result<usize, String> {
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = &mut self.recorded_random {
            let result = recorded.take("enemy_spawn_delay", _actor, "enemy_spawn", None)?;
            let super::recorded_rng::RecordedResult::EnemySpawnDelay { option } = result else {
                return Err("expected recorded enemy spawn delay".into());
            };
            if option >= options {
                return Err(format!(
                    "illegal enemy spawn delay option {option} for {_actor}: expected 0..{options}"
                ));
            }
            return Ok(option);
        }
        let rng = self
            .enemy_spawn_delays
            .as_mut()
            .ok_or("enemy spawn delay stream is missing")?;
        let modulus = options as u64;
        // 排除无法平分的区间，使每个选项等概率。
        let threshold = modulus.wrapping_neg() % modulus;
        loop {
            let sample = rng.next_u64();
            if sample >= threshold {
                return Ok((sample % modulus) as usize);
            }
        }
    }

    /// 按阵位顺序累加正权重，全零时从完整候选池等概率抽取。
    pub(super) fn draw_by_score(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        ids: &mut [UnitId],
    ) -> Result<UnitId, String> {
        // 评分按场景登记的实例查询，抽取结果和严格记录保留当前出场实例。
        let scores = self
            .input
            .mechanics
            .target_scores
            .get(&self.units[actor.index()].spec.rule_id);
        self.draw_weighted_target(actor, action, ids, scores)
    }

    /// 候选按当次可选实例排列，权重以对应的场景单位为键。只有多选时消耗随机数。
    pub(super) fn draw_weighted_target(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        ids: &mut [UnitId],
        scores: Option<&std::collections::BTreeMap<UnitId, f64>>,
    ) -> Result<UnitId, String> {
        if ids.is_empty() {
            return Err("missing selectable target for weighted draw".into());
        }
        let mut total = 0.;
        let mut count = 0;
        let score = |i: UnitId| {
            scores
                .and_then(|scores| scores.get(&self.units[i.index()].spec.rule_id))
                .copied()
                .unwrap_or(0.)
        };
        for pos in 0..ids.len() {
            let i = ids[pos];
            let w = score(i);
            if w > 0. {
                total = finite(total + w, "target weight sum")?;
                ids[count] = i;
                count += 1;
            }
        }
        if count == 1 || ids.len() == 1 {
            return Ok(ids[0]);
        }
        if count == 0 {
            return self.draw_target(actor, action, ids, TargetDraw::Formation);
        }
        #[cfg(feature = "diagnostics")]
        if self.recorded_random.is_some() {
            return self.recorded_target(actor, action, &ids[..count], TargetDraw::Formation);
        }
        let mut sample = uniform(&mut self.targets) * total;
        for &i in &ids[..count] {
            sample -= score(i);
            if sample < 0. {
                return Ok(i);
            }
        }
        Ok(ids[count - 1])
    }

    /// 在每人基础分上独立加随机分。先排除上界也无法胜出的候选。
    /// 回放记录一次最终人选，只有真实可获选的实例能通过核对。
    pub(super) fn draw_bonus_target(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        ids: &mut [UnitId],
        scores: &std::collections::BTreeMap<UnitId, f64>,
        bonus: crate::model::AutoScoreBonus,
    ) -> Result<Option<UnitId>, String> {
        let range = |i: UnitId| {
            let base = scores
                .get(&self.units[i.index()].spec.rule_id)
                .copied()
                .unwrap_or_default();
            (base, if i == actor { bonus.own } else { bonus.other })
        };
        let Some(floor) = ids.iter().map(|&i| range(i).0).reduce(f64::max) else {
            return Ok(None);
        };
        let mut n = 0;
        let fixed_top = ids.iter().all(|&i| {
            let (base, width) = range(i);
            base != floor || width == 0.
        });
        for index in 0..ids.len() {
            let i = ids[index];
            let (base, width) = range(i);
            let upper = finite(base + width, "automatic score bound")?;
            if (base == floor && (fixed_top || width > 0.)) || upper > floor {
                ids[n] = i;
                n += 1;
            }
        }
        let choices = &ids[..n];
        if n == 1 {
            return Ok(Some(choices[0]));
        }
        // 分布相同时，最高分等概率落在任意候选上。
        if choices.iter().all(|&i| range(i) == range(choices[0])) {
            return self
                .draw_target(actor, action, choices, TargetDraw::Formation)
                .map(Some);
        }
        #[cfg(feature = "diagnostics")]
        if self.recorded_random.is_some() {
            return self
                .recorded_target(actor, action, choices, TargetDraw::Formation)
                .map(Some);
        }
        let mut best = None;
        for &i in choices {
            let (base, width) = range(i);
            let sample = if width > 0. {
                uniform(&mut self.targets) * width
            } else {
                0.
            };
            let score = finite(base + sample, "automatic target score")?;
            if best.is_none_or(|(_, previous)| score > previous) {
                best = Some((i, score));
            }
        }
        Ok(best.map(|(i, _)| i))
    }

    /// 按严格记录或固定种子从当前候选实例中选出目标。
    pub(super) fn draw_target(
        &mut self,
        _actor: UnitId,
        _action: crate::engine::EffectOrigin<'_>,
        candidates: &[UnitId],
        draw: TargetDraw,
    ) -> Result<UnitId, String> {
        if draw == TargetDraw::TauntEnemy {
            let total = candidates.iter().try_fold(0.0, |sum, &i| {
                finite(sum + self.total(i, Attribute::Taunt)?, "taunt sum")
            })?;
            #[cfg(feature = "diagnostics")]
            if self.recorded_random.is_some() {
                let mut eligible = Vec::new();
                for &i in candidates {
                    let weight = self.total(i, Attribute::Taunt)?;
                    if weight < 0.0 || total <= 0.0 {
                        return Err(
                            "recorded taunt draw requires nonnegative weights and a positive total"
                                .into(),
                        );
                    }
                    if weight > 0.0 {
                        eligible.push(i);
                    }
                }
                return self.recorded_target(_actor, _action, &eligible, draw);
            }
            let mut sample = uniform(&mut self.targets) * total;
            for &i in candidates {
                let weight = self.total(i, Attribute::Taunt)?;
                if sample < weight {
                    return Ok(i);
                }
                sample -= weight;
            }
            // 浮点累加刚好落在上界时沿用最后一名候选。
            return candidates
                .last()
                .copied()
                .ok_or_else(|| "target selection unexpectedly empty".into());
        }
        #[cfg(feature = "diagnostics")]
        if self.recorded_random.is_some() {
            return self.recorded_target(_actor, _action, candidates, draw);
        }
        if draw.is_reporter() {
            if let [only] = candidates {
                return Ok(*only);
            }
            let rng = self
                .reporter_targets
                .as_mut()
                .ok_or("reporter random stream is missing")?;
            return Ok(candidates[(uniform(rng) * candidates.len() as f64) as usize]);
        }
        Ok(candidates[(uniform(&mut self.targets) * candidates.len() as f64) as usize])
    }

    /// 唯一候选可以直接确定，其余抽取严格匹配当前候选中的实例。
    #[cfg(feature = "diagnostics")]
    fn recorded_target(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        candidates: &[UnitId],
        draw: TargetDraw,
    ) -> Result<UnitId, String> {
        if let [only] = candidates {
            return Ok(*only);
        }
        let recorded = self
            .recorded_random
            .as_mut()
            .expect("recorded_target requires a recorded random source");
        let result = recorded.take(draw.kind(), actor, action.label(), None)?;
        let target = result.target().ok_or("expected a recorded target result")?;
        if !candidates.contains(&target) {
            let source = recorded.describe_source(actor, action.label());
            return Err(format!(
                "illegal {} target {} from {source}: outside the current pool",
                draw.kind(),
                self.public_ids.unit(target)
            ));
        }
        Ok(target)
    }
}
