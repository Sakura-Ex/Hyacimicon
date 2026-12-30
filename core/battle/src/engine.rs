//! 分步会话与同步运行入口，共用同一套战斗推进。
use crate::{
    decision::*,
    elements::{DamageElement, Element},
    engine::timeline::{Timeline, DISTANCE},
    math,
    model::links::{Event as LinkEvent, Links},
    model::*,
    modifiers::{InheritedValue, ModifierBook, ModifierId, Property},
};
use rand_chacha::ChaCha8Rng;

/// 效果执行期间保留最初的来源。变量触发的后续事件沿用同一个键，
/// 即使没有专属监听，也能与动作来源和无来源事件区分。
#[derive(Clone, Copy, Debug)]
enum EffectOrigin<'a> {
    Action(&'a str),
    Variable(&'a crate::variables::ValueKey),
}
impl<'a> EffectOrigin<'a> {
    fn action(self) -> Option<&'a str> {
        match self {
            Self::Action(id) => Some(id),
            Self::Variable(_) => None,
        }
    }
    #[cfg(feature = "diagnostics")]
    fn label(self) -> &'a str {
        match self {
            Self::Action(id) => id,
            Self::Variable(key) => key.as_str(),
        }
    }
}
impl<'a> From<&'a str> for EffectOrigin<'a> {
    fn from(id: &'a str) -> Self {
        Self::Action(id)
    }
}
impl<'a> From<&'a String> for EffectOrigin<'a> {
    fn from(id: &'a String) -> Self {
        Self::Action(id)
    }
}

// 编译时排除回放及其参数构造，正式执行保留同一套规则分派。
macro_rules! trace {
    ($state:expr, $kind:expr, $actor:expr, $target:expr $(,)?) => {
        trace!($state, $kind, $actor, $target, None, None);
    };
    ($state:expr, $kind:expr, $actor:expr, $target:expr, $action:expr $(,)?) => {
        trace!($state, $kind, $actor, $target, $action, None);
    };
    ($state:expr, $kind:expr, $actor:expr, $target:expr, $action:expr, $amount:expr $(,)?) => {
        #[cfg(feature = "diagnostics")]
        if $state.trace {
            $state.emit(
                $kind,
                $actor,
                Option::<UnitId>::from($target).map(Source::Unit),
                Option::<&str>::from($action),
                TraceData::Value(Option::<f64>::from($amount)),
            );
        }
    };
}

/// 动作声明归属和类型，伤害携带命中结果，其余日志按需记录数值。
#[cfg(feature = "diagnostics")]
enum TraceData<'a> {
    Action(UnitId, ActionKind),
    Damage(f64, &'a DamageResult),
    Value(Option<f64>),
}

use crate::mechanics::attributes::{Attribute, Read};
mod action;
use action::{ActionId, ActionTable, EventNameId, EventNames};
mod assist;
mod attributes;
mod automatic;
mod combat;
mod companions;
mod currency_wars;
mod effects;
mod elation;
mod independent;
mod listeners;
use independent::{IndependentAction, IndependentId, Independents};
mod declarations;
mod modifier_index;
mod observation;
mod operations;
mod performers;
mod resolution_batch;
mod resources;
mod result;
mod rng;
mod runtime;
mod session;
mod shield;
mod state;
mod timeline;

use combat::{DamageFormula, DamageResult, HitContext, HitKind, StandardDamage};
use currency_wars::{starskiff, CurrencyWarsDamage};
use effects::{
    check_nonnegative, finite, DamageReport, EventContext, EventLimits, EventResult, Source,
};
use operations::{BoundOperation, CastMode};
#[cfg(feature = "diagnostics")]
pub(crate) use recorded_rng::RecordedDraw;
#[cfg(feature = "diagnostics")]
use rng::recorded_rng;
use rng::stream;
use state::{Pending, PendingDeathRattle, PublicIds, Reaction, State};
use timeline::axis::{self, Axis, AxisKind, SummonAxis, SummonId, COUNTDOWN};
#[cfg(feature = "diagnostics")]
use Source::Axis as TraceAxis;

pub use session::{BattleSession, BattleStep, PreparedBattle};

/// 诊断报告记录的随机算法及分流版本。
#[cfg(feature = "diagnostics")]
pub const RNG_ALGORITHM: &str =
    "ChaCha8Rng/rand_chacha=0.9.0; SHA256-separated target/critical/element streams v1";
/// 单场诊断回放的条数上限。
#[cfg(feature = "diagnostics")]
const TRACE_LIMIT: usize = 100_000;

/// 使用内置自动战斗完成一场战斗，输入配置保持只读。
///
/// seed initializes independent target, critical, element, and optional birth-delay streams.
pub fn simulate(input: &Scenario, seed: u64) -> Result<BattleResult, String> {
    simulate_cancellable(input, seed, &mut || false)
}

/// 使用内置自动战斗运行，并在完整动作边界检查取消。
///
/// 取消得到 Incomplete/Cancelled；清场及已到期的 Turn/Cycle 收尾按规则先结算。
pub fn simulate_cancellable(
    input: &Scenario,
    seed: u64,
    cancel: &mut impl FnMut() -> bool,
) -> Result<BattleResult, String> {
    BattleSession::new(input, seed)?.run_automatic(cancel)
}

/// 让外部策略从当前合法操作中选招，执行规则由同一会话维护。
///
/// policy 可以保存自身记忆；cancel 在调度边界轮询，执行错误保持为 Err。
pub fn simulate_with_policy(
    input: &Scenario,
    seed: u64,
    cancel: &mut impl FnMut() -> bool,
    policy: &mut impl Policy,
) -> Result<BattleResult, String> {
    BattleSession::new(input, seed)?.run_with_policy(cancel, policy)
}
