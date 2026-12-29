//! 固定种子随机流与严格回放。选人记录按抽取时的合法实例集合核对。
#[cfg(feature = "diagnostics")]
pub(super) mod recorded_rng;

use super::{finite, Attribute, DamageFormula, EffectOrigin, Element, State};
use crate::model::UnitId;
use rand_chacha::ChaCha8Rng;
use rand_core::{RngCore, SeedableRng};
#[cfg(feature = "diagnostics")]
use recorded_rng::RecordedResult;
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
    pub(super) recorded_random: &'r mut Option<recorded_rng::RecordedRandom>,
}
impl HitRng<'_> {
    pub(super) fn roll_lucky_hit(
        &mut self,
        _actor: UnitId,
        _action: EffectOrigin<'_>,
        _victim: UnitId,
        rate: f64,
    ) -> Result<bool, String> {
        if rate <= 0.0 || rate >= 1.0 {
            return Ok(rate >= 1.0);
        }
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = self.recorded_random.as_mut() {
            return recorded.roll("lucky_hit", _actor, _action, _victim);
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
        _action: EffectOrigin<'_>,
        _victim: UnitId,
        rate: f64,
    ) -> Result<bool, String> {
        // 普通暴击即使概率确定也推进随机流，严格回放只消费不确定的判定。
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = self.recorded_random.as_mut() {
            let rate = finite(rate, "recorded critical rate")?;
            if rate <= 0.0 || rate >= 1.0 {
                return Ok(rate >= 1.0);
            }
            return recorded.roll("critical", _actor, _action, _victim);
        }
        Ok(uniform(self.criticals) < rate)
    }
}
impl<F: DamageFormula> State<'_, F> {
    /// 每次随机元素伤害段抽取一次，段内所有受击者共享该元素。
    pub(super) fn draw_damage_element(
        &mut self,
        _actor: UnitId,
        _action: EffectOrigin<'_>,
    ) -> Result<Element, String> {
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = self.recorded_random.as_mut() {
            return match recorded.take("damage_element", _actor, _action.label(), None)? {
                RecordedResult::DamageElement { element } => Ok(element),
                _ => Err("expected recorded damage element".into()),
            };
        }
        Ok(Element::ALL[(uniform(&mut self.elements) * Element::ALL.len() as f64) as usize])
    }

    /// 从效果随机流等概率取闭区间整数。拒绝不能平分的尾段，避免取模偏差。
    pub(super) fn draw_effect_integer(
        &mut self,
        _actor: UnitId,
        _action: EffectOrigin<'_>,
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
            let RecordedResult::RandomInteger { value } = result else {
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
        _action: EffectOrigin<'_>,
        _target: UnitId,
        rate: f64,
    ) -> Result<bool, String> {
        if rate <= 0.0 || rate >= 1.0 {
            return Ok(rate >= 1.0);
        }
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = self.recorded_random.as_mut() {
            return recorded.roll("effect_chance", _actor, _action, _target);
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
            let RecordedResult::EnemySpawnDelay { option } = result else {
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
        action: EffectOrigin<'_>,
        ids: &mut [UnitId],
    ) -> Result<UnitId, String> {
        // 评分按场景登记的实例查询，抽取结果和严格记录保留当前出场实例。
        let rule_id = |id: UnitId| self.units[id].spec.rule_id;
        let scores = self.rules().target_scores.get(&rule_id(actor));
        let score = |i| {
            scores
                .and_then(|row| row.get(&rule_id(i)))
                .copied()
                .unwrap_or(0.)
        };
        let mut total = 0.;
        let mut count = 0;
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
        let candidates = &ids[..count];
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = &mut self.recorded_random {
            return recorded.target(actor, action, candidates, TargetDraw::Formation);
        }
        let mut sample = uniform(&mut self.targets) * total;
        for &i in candidates {
            sample -= score(i);
            if sample < 0. {
                return Ok(i);
            }
        }
        Ok(ids[count - 1])
    }

    /// 按严格记录或固定种子从当前候选实例中选出目标。
    pub(super) fn draw_target(
        &mut self,
        _actor: UnitId,
        _action: EffectOrigin<'_>,
        candidates: &[UnitId],
        draw: TargetDraw,
    ) -> Result<UnitId, String> {
        if draw == TargetDraw::TauntEnemy {
            let mut total = 0.0;
            #[cfg(feature = "diagnostics")]
            let mut eligible = Vec::new();
            #[cfg(feature = "diagnostics")]
            let mut negative = false;
            for &i in candidates {
                let weight = self.total(i, Attribute::Taunt)?;
                total = finite(total + weight, "taunt sum")?;
                #[cfg(feature = "diagnostics")]
                if self.recorded_random.is_some() {
                    negative |= weight < 0.0;
                    if weight > 0.0 {
                        eligible.push(i);
                    }
                }
            }
            #[cfg(feature = "diagnostics")]
            if let Some(recorded) = &mut self.recorded_random {
                // 先核对全部属性和总和，再报告严格回放中的非法权重。
                if negative || (total <= 0.0 && !candidates.is_empty()) {
                    return Err(
                        "recorded taunt draw requires nonnegative weights and a positive total"
                            .into(),
                    );
                }
                return recorded.target(_actor, _action, &eligible, draw);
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
        if let Some(recorded) = &mut self.recorded_random {
            return recorded.target(_actor, _action, candidates, draw);
        }
        let rng = match draw {
            TargetDraw::ReporterMark | TargetDraw::ReporterDeathTarget => {
                if let [only] = candidates {
                    return Ok(*only);
                }
                self.reporter_targets
                    .as_mut()
                    .ok_or("reporter random stream is missing")?
            }
            _ => &mut self.targets,
        };
        Ok(candidates[(uniform(rng) * candidates.len() as f64) as usize])
    }
}
