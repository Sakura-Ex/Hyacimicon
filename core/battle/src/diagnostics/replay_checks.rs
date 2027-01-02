//! Compare independent observations against the actual replay boundaries.
use crate::{
    decision::{Decision, Observation},
    engine::BattleStep,
    model::{BattleResult, Outcome, Termination, UnitId, UnitResult},
};
use serde::{
    de::{value::MapAccessDeserializer, IntoDeserializer, MapAccess, Visitor},
    Deserialize, Deserializer,
};
use std::{
    collections::BTreeSet,
    fmt::{self, Debug},
    marker::PhantomData,
};

/// An omitted field leaves the value unchecked; an explicit null is invalid.
pub(super) fn provided<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

/// Require named fields without converting the map into a duplicate-dropping value.
#[derive(Debug)]
struct Object<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for ObjectVisitor<T> {
            type Value = Object<T>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an object with named fields")
            }

            fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<Self::Value, M::Error> {
                T::deserialize(MapAccessDeserializer::new(map)).map(Object)
            }
        }

        deserializer.deserialize_map(ObjectVisitor(PhantomData))
    }
}

pub(super) fn provided_object<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Object::deserialize(deserializer).map(|Object(value)| Some(value))
}

fn unit_expectations<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<UnitExpectation>, D::Error> {
    let objects = Vec::<Object<UnitExpectation>>::deserialize(deserializer)?;
    Ok(objects.into_iter().map(|Object(unit)| unit).collect())
}

fn provided_enum<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    provided(String::deserialize(deserializer)?.into_deserializer())
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum NumberExpectation {
    Exact(f64),
    Approximate(Object<Approximation>),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Approximation {
    value: f64,
    abs_tol: f64,
}

/// 缺省字段跳过核对。枚举和整数精确比较，连续数值使用脚本指定的容差。
trait FieldExpectation<T> {
    fn check(&self, actual: T, field: &str) -> Result<(), String>;
}

impl<T: Debug + PartialEq> FieldExpectation<T> for Option<T> {
    fn check(&self, actual: T, field: &str) -> Result<(), String> {
        match self {
            Some(expected) if *expected != actual => Err(format!(
                "{field} mismatch: expected {expected:?}, got {actual:?}"
            )),
            _ => Ok(()),
        }
    }
}

impl FieldExpectation<f64> for Option<NumberExpectation> {
    fn check(&self, actual: f64, field: &str) -> Result<(), String> {
        let (value, tolerance) = match self {
            None => return Ok(()),
            Some(NumberExpectation::Exact(value)) => (*value, 0.0),
            Some(NumberExpectation::Approximate(Object(approx))) => (approx.value, approx.abs_tol),
        };
        if !value.is_finite() || !tolerance.is_finite() || tolerance < 0.0 {
            return Err(format!(
                "{field}: expected a finite value and nonnegative finite abs_tol, got {value:?} and {tolerance:?}"
            ));
        }
        if !actual.is_finite() || (actual - value).abs() > tolerance {
            return Err(format!(
                "{field} mismatch: expected {value:?} (abs_tol {tolerance:?}), got {actual:?}"
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StateExpectation {
    #[serde(default, deserialize_with = "provided")]
    wave: Option<usize>,
    #[serde(default, deserialize_with = "provided")]
    cycle: Option<usize>,
    #[serde(default, deserialize_with = "provided")]
    elapsed_av: Option<NumberExpectation>,
    #[serde(default, deserialize_with = "provided")]
    cycle_remaining_av: Option<NumberExpectation>,
    #[serde(default, deserialize_with = "provided")]
    remaining_av: Option<NumberExpectation>,
    #[serde(default, deserialize_with = "provided")]
    ally_skill_points: Option<u8>,
    #[serde(default, deserialize_with = "provided")]
    enemy_skill_points: Option<u8>,
    #[serde(default, deserialize_with = "unit_expectations")]
    units: Vec<UnitExpectation>,
}

impl StateExpectation {
    /// 直接核对决策观测或终局快照。两者的已用 AV 分别为 now 和 elapsed_av。
    pub(super) fn verify(&self, wave: usize, step: BattleStep<'_>) -> Result<(), String> {
        let (BattleStep::Decision(Decision {
            observation:
                Observation {
                    cycle,
                    now: elapsed_av,
                    cycle_remaining_av,
                    remaining_av,
                    ally_skill_points,
                    enemy_skill_points,
                    units,
                    ..
                },
            ..
        })
        | BattleStep::Finished(BattleResult {
            cycle,
            elapsed_av,
            cycle_remaining_av,
            remaining_av,
            ally_skill_points,
            enemy_skill_points,
            units,
            ..
        })) = step;
        self.wave.check(wave, "wave")?;
        self.cycle.check(*cycle, "cycle")?;
        self.elapsed_av.check(*elapsed_av, "elapsed_av")?;
        self.cycle_remaining_av
            .check(*cycle_remaining_av, "cycle_remaining_av")?;
        self.remaining_av.check(*remaining_av, "remaining_av")?;
        self.ally_skill_points
            .check(*ally_skill_points, "ally_skill_points")?;
        self.enemy_skill_points
            .check(*enemy_skill_points, "enemy_skill_points")?;

        let mut requested = BTreeSet::new();
        for expected in &self.units {
            if !requested.insert(expected.id) {
                return Err(format!("duplicate expected unit ID {}", expected.id));
            }
            let actual = units
                .iter()
                .find(|unit| unit.id == expected.id)
                .ok_or_else(|| format!("unit {} is not in this snapshot", expected.id))?;
            expected
                .verify(actual)
                .map_err(|error| format!("unit {}.{error}", expected.id))?;
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UnitExpectation {
    id: UnitId,
    #[serde(default, deserialize_with = "provided")]
    phase: Option<u32>,
    #[serde(default, deserialize_with = "provided")]
    hp: Option<NumberExpectation>,
    max_hp: Option<NumberExpectation>,
    recoverable_hp_cap: Option<NumberExpectation>,
    accumulated_hp_loss: Option<NumberExpectation>,
    #[serde(default, deserialize_with = "provided")]
    shield: Option<NumberExpectation>,
    #[serde(default, deserialize_with = "provided")]
    energy: Option<NumberExpectation>,
    #[serde(default, deserialize_with = "provided")]
    ultimate_resource: Option<NumberExpectation>,
    #[serde(default, deserialize_with = "provided")]
    toughness: Option<NumberExpectation>,
    #[serde(default, deserialize_with = "provided")]
    exo_toughness: Option<NumberExpectation>,
    #[serde(default, deserialize_with = "provided")]
    alive: Option<bool>,
    #[serde(default, deserialize_with = "provided")]
    revivals_left: Option<u8>,
}

impl UnitExpectation {
    fn verify(&self, actual: &UnitResult) -> Result<(), String> {
        self.phase.check(actual.phase, "phase")?;
        self.hp.check(actual.hp, "hp")?;
        self.max_hp.check(actual.max_hp, "max_hp")?;
        self.recoverable_hp_cap
            .check(actual.recoverable_hp_cap, "recoverable_hp_cap")?;
        self.accumulated_hp_loss
            .check(actual.accumulated_hp_loss, "accumulated_hp_loss")?;
        self.shield.check(actual.shield, "shield")?;
        self.energy.check(actual.energy, "energy")?;
        match actual.ultimate_resource {
            Some(balance) => self.ultimate_resource.check(balance, "ultimate_resource")?,
            None if self.ultimate_resource.is_some() => {
                return Err("ultimate_resource is not configured".into())
            }
            None => {}
        }
        self.toughness.check(actual.toughness, "toughness")?;
        self.exo_toughness
            .check(actual.exo_toughness, "exo_toughness")?;
        self.alive.check(actual.alive, "alive")?;
        self.revivals_left
            .check(actual.revivals_left, "revivals_left")
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResultExpectation {
    #[serde(default, deserialize_with = "provided_enum")]
    outcome: Option<Outcome>,
    #[serde(default, deserialize_with = "provided_enum")]
    termination: Option<Termination>,
    #[serde(default, deserialize_with = "provided")]
    penalty_av: Option<NumberExpectation>,
    #[serde(default, deserialize_with = "provided")]
    actions: Option<u32>,
    #[serde(default, deserialize_with = "provided")]
    waves_cleared: Option<usize>,
    #[serde(default, deserialize_with = "provided_object")]
    state: Option<StateExpectation>,
}

impl ResultExpectation {
    pub(super) fn verify(&self, wave: usize, result: &BattleResult) -> Result<(), String> {
        self.outcome.check(result.outcome, "outcome")?;
        self.termination.check(result.termination, "termination")?;
        self.penalty_av.check(result.penalty_av, "penalty_av")?;
        self.actions.check(result.actions, "actions")?;
        self.waves_cleared
            .check(result.waves_cleared, "waves_cleared")?;
        if let Some(state) = &self.state {
            state
                .verify(wave, BattleStep::Finished(result))
                .map_err(|error| format!("state: {error}"))?;
        }
        Ok(())
    }
}
