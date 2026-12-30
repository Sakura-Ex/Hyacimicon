//! 创建 [`BattleSession`] 逐步选招，或调用 [`simulate`] 直接取得战果。
//!
//! [`BattleSession`] 的示例从一份 [`Scenario`] 启动会话，在同一决策处分支试选。
//! 要从开场重跑多次，可复用 [`PreparedBattle`]。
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
    Damage(&'a combat::DamageReceipt),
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
mod outcome;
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

use combat::{DamageFormula, DamageReport, DamageResult, HitContext, HitKind, StandardDamage};
use currency_wars::{starskiff, CurrencyWarsDamage};
use effects::{check_nonnegative, finite, EventContext, EventLimits, EventResult, Source};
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
/// `seed` 初始化本场的随机流。选招和选人规则在 [`Mechanics::automatic_actions`] 等字段中登记。
/// 场景校验或执行失败时返回错误。达到动作数上限时的战果见 [`Termination`]。需要中途停止时用 [`simulate_cancellable`]。
pub fn simulate(input: &Scenario, seed: u64) -> Result<BattleResult, String> {
    simulate_cancellable(input, seed, &mut || false)
}

/// 使用内置自动战斗运行，并在完整动作边界检查取消。
///
/// 取消时返回 [`Outcome::Incomplete`] 和 [`Termination::Cancelled`]。已到期的回合与轮次优先收尾。
pub fn simulate_cancellable(
    input: &Scenario,
    seed: u64,
    cancel: &mut impl FnMut() -> bool,
) -> Result<BattleResult, String> {
    BattleSession::new(input, seed)?.run_automatic(cancel)
}

/// 让外部策略从当前合法操作中选招，执行规则由同一会话维护。
///
/// 每次开放决策时调用 [`Policy::decide`]。策略可以保留记忆，主目标由引擎选择。
/// 需要手动点名时用 [`BattleSession::submit_targeted`]。非法选择和执行错误通过 `Err` 返回。
pub fn simulate_with_policy(
    input: &Scenario,
    seed: u64,
    cancel: &mut impl FnMut() -> bool,
    policy: &mut impl Policy,
) -> Result<BattleResult, String> {
    BattleSession::new(input, seed)?.run_with_policy(cancel, policy)
}
