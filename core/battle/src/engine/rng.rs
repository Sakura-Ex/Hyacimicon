//! Fixed seed streams and replay-time selection against the current legal pool.
#[cfg(feature = "diagnostics")]
pub(super) mod recorded_rng;

#[cfg(feature = "diagnostics")]
use super::state::CombatUnit;
use super::{finite, Attribute, DamageFormula, Element, State};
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

/// A record's name must identify the executing or struck instance at the draw.
#[cfg(feature = "diagnostics")]
fn recorded_unit_id<'a>(
    units: &'a [CombatUnit],
    index: usize,
    role: &str,
) -> Result<&'a str, String> {
    let id = units[index].spec.id;
    if units
        .iter()
        .enumerate()
        .any(|(other, unit)| other != index && unit.alive() && unit.spec.id == id)
    {
        return Err(format!("ambiguous recorded {role} {id:?}"));
    }
    Ok(id)
}

/// 单次计算仅借用所需的随机源与严格回放游标。
pub(super) struct HitRng<'r> {
    pub(super) criticals: &'r mut ChaCha8Rng,
    pub(super) lucky_hits: &'r mut Option<ChaCha8Rng>,
    #[cfg(feature = "diagnostics")]
    pub(super) recorded_random: &'r mut Option<super::recorded_rng::RecordedRandom>,
    #[cfg(feature = "diagnostics")]
    pub(super) units: &'r [CombatUnit<'r>],
}
impl HitRng<'_> {
    pub(super) fn roll_lucky_hit(
        &mut self,
        _actor: usize,
        _action: crate::engine::EffectOrigin<'_>,
        _victim: usize,
        rate: f64,
    ) -> Result<bool, String> {
        if rate <= 0.0 || rate >= 1.0 {
            return Ok(rate >= 1.0);
        }
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = self.recorded_random.as_mut() {
            let actor = recorded_unit_id(self.units, _actor, "actor")?;
            let victim = recorded_unit_id(self.units, _victim, "lucky hit target")?;
            let result = recorded.take("lucky_hit", actor, _action.label(), Some(victim))?;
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
        _actor: usize,
        _action: crate::engine::EffectOrigin<'_>,
        _victim: usize,
        rate: f64,
    ) -> Result<bool, String> {
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = self.recorded_random.as_mut() {
            let rate = finite(rate, "recorded critical rate")?;
            if rate <= 0.0 || rate >= 1.0 {
                return Ok(rate >= 1.0);
            }
            let actor = recorded_unit_id(self.units, _actor, "actor")?;
            let victim = recorded_unit_id(self.units, _victim, "critical target")?;
            let result = recorded.take("critical", actor, _action.label(), Some(victim))?;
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
        _actor: usize,
        _action: crate::engine::EffectOrigin<'_>,
    ) -> Result<Element, String> {
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = self.recorded_random.as_mut() {
            let actor = recorded_unit_id(&self.units, _actor, "actor")?;
            let result = recorded.take("damage_element", actor, _action.label(), None)?;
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
        _actor: usize,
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
            let actor = recorded_unit_id(&self.units, _actor, "actor")?;
            let result = recorded.take("random_integer", actor, _action.label(), None)?;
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
        _actor: usize,
        _action: crate::engine::EffectOrigin<'_>,
        _target: usize,
        rate: f64,
    ) -> Result<bool, String> {
        if rate <= 0.0 || rate >= 1.0 {
            return Ok(rate >= 1.0);
        }
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = self.recorded_random.as_mut() {
            let actor = recorded_unit_id(&self.units, _actor, "actor")?;
            let target = recorded_unit_id(&self.units, _target, "effect target")?;
            let result = recorded.take("effect_chance", actor, _action.label(), Some(target))?;
            return Ok(matches!(
                result,
                super::recorded_rng::RecordedResult::EffectChance { success: true, .. }
            ));
        }
        Ok(uniform(&mut self.effect_chances) < rate)
    }

    /// Select one configured birth delay, or consume its exact recorded option.
    pub(super) fn draw_enemy_spawn_delay(
        &mut self,
        _actor: usize,
        options: usize,
    ) -> Result<usize, String> {
        #[cfg(feature = "diagnostics")]
        if let Some(recorded) = &mut self.recorded_random {
            let id = self.units[_actor].spec.id;
            let result = recorded.take("enemy_spawn_delay", id, "enemy_spawn", None)?;
            let super::recorded_rng::RecordedResult::EnemySpawnDelay { option } = result else {
                return Err("expected recorded enemy spawn delay".into());
            };
            if option >= options {
                return Err(format!(
                    "illegal enemy spawn delay option {option} for {id:?}: expected 0..{options}"
                ));
            }
            return Ok(option);
        }
        let rng = self
            .enemy_spawn_delays
            .as_mut()
            .ok_or("enemy spawn delay stream is missing")?;
        let modulus = options as u64;
        // Reject the incomplete residue class so each option has equal probability.
        let threshold = modulus.wrapping_neg() % modulus;
        loop {
            let sample = rng.next_u64();
            if sample >= threshold {
                return Ok((sample % modulus) as usize);
            }
        }
    }

    pub(super) fn draw_by_score(
        &mut self,
        actor: usize,
        action: crate::engine::EffectOrigin<'_>,
        ids: &mut [usize],
    ) -> Result<usize, String> {
        let scores = &self.units[actor].dynamic_values;
        let mut total = 0.;
        let mut count = 0;
        let score = |i: usize| {
            scores
                .get(&self.units[i].target_score)
                .copied()
                .unwrap_or(0.)
        };
        for pos in 0..ids.len() {
            let i = ids[pos];
            let w = score(i);
            if w < 0. {
                return Err("negative target weight".into());
            }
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

    /// Select from the current pool using either the recorded result or the seeded draw.
    pub(super) fn draw_target(
        &mut self,
        _actor: usize,
        _action: crate::engine::EffectOrigin<'_>,
        candidates: &[usize],
        draw: TargetDraw,
    ) -> Result<usize, String> {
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
            // Preserve the seeded fallback at the upper floating-point edge.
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

    #[cfg(feature = "diagnostics")]
    fn recorded_target(
        &mut self,
        actor: usize,
        action: crate::engine::EffectOrigin<'_>,
        candidates: &[usize],
        draw: TargetDraw,
    ) -> Result<usize, String> {
        if let [only] = candidates {
            return Ok(*only);
        }
        // Reporter owners are determined by each resolved hit or death.
        // Same-ID instances consume their records in that runtime order.
        let source = if draw.is_reporter() {
            self.units[actor].spec.id
        } else {
            recorded_unit_id(&self.units, actor, "actor")?
        };
        let result = self
            .recorded_random
            .as_mut()
            .ok_or("recorded random source is missing")?
            .take(draw.kind(), source, action.label(), None)?;
        let target = result.target().ok_or("expected a recorded target result")?;
        let mut eligible = candidates
            .iter()
            .copied()
            .filter(|&i| self.units[i].spec.id == target);
        let index = eligible.next().ok_or_else(|| {
            format!(
                "illegal {} target {target:?} from {source:?}/{action:?}: outside the current pool",
                draw.kind()
            )
        })?;
        if eligible.next().is_some() {
            return Err(format!(
                "ambiguous {} target {target:?} from {source:?}/{action:?}",
                draw.kind()
            ));
        }
        Ok(index)
    }
}
