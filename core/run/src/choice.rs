//! 一轮候选与刷新进度。玩法校验内容和目标，会话核对操作所属的对局与版本。
//!
//! [ChoiceState] 持有固定数组或运行时给出的候选组。调用方先预览，再提交已揭晓的替换内容。
//! 单格按位置更新，整组刷新只消耗一次。已用次数随本轮选择保留，创建新一轮后重新计数。
//!
//! ```
//! use run_core::choice::{ChoiceState, RefreshLimit, RefreshPrice, RefreshRule, RefreshTarget};
//!
//! let mut menu = ChoiceState::new([10, 20, 30], RefreshRule::single(RefreshLimit::PerSlot(1)))?;
//! let target = RefreshTarget::Slot(1);
//! assert_eq!(menu.preview(target)?.price, 0);
//! menu.refresh(target, [10, 21, 30], None)?;
//! assert_eq!(menu.options(), &[10, 21, 30]);
//! assert_eq!(menu.remaining(1)?, Some(0));
//! assert_eq!(menu.remaining(0)?, Some(1));
//! # Ok::<_, run_core::choice::ChoiceError>(())
//! ```
use crate::RunState;
pub use crate::choice_pool::{CandidatePool, PoolError};

/// 本次替换的范围。单格下标从零开始。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshTarget {
    /// 保留其余格，即使新旧内容相同也算一次刷新。
    Slot(usize),
    /// 一次替换整组，保持组数。
    All,
}

/// 每轮初始刷新额度。零次表示锁定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshLimit {
    /// 每格各有指定次数，适用于单格刷新。
    PerSlot(u32),
    /// 同一轮的所有刷新共用。
    Shared(u32),
    /// 仅受价格和支付能力限制。
    Unlimited,
}

/// 价格按本轮已成功刷新的总次数计算，交替刷新不同格也累计。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshPrice {
    /// 每次支付的金币，零表示免费。
    Fixed(u32),
    /// 前 `count` 次每次付 `initial` 金币，此后每次付 `later` 金币。
    Tiered {
        /// 初始价格适用的刷新次数。
        count: u32,
        /// 在前 `count` 次内每次需要的金币。
        initial: u32,
        /// 初始次数用完后的单次金币价格。
        later: u32,
    },
}

impl RefreshPrice {
    pub(crate) fn with_credits(self, used: u32, prepaid: u32) -> u32 {
        if used < prepaid {
            0
        } else {
            self.at(used - prepaid)
        }
    }

    fn at(self, used: u32) -> u32 {
        match self {
            Self::Fixed(price) => price,
            Self::Tiered {
                count,
                initial,
                later,
            } => {
                if used < count {
                    initial
                } else {
                    later
                }
            }
        }
    }
}

/// 一轮选择的固定规则。单格与整组分别构造，整组只用共享额度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefreshRule {
    group: bool,
    limit: RefreshLimit,
    price: RefreshPrice,
}

impl RefreshRule {
    /// 单格刷新，默认免费。
    pub fn single(limit: RefreshLimit) -> Self {
        Self {
            group: false,
            limit,
            price: RefreshPrice::Fixed(0),
        }
    }

    /// 整组刷新，默认免费，次数按组消耗。
    pub fn group(times: u32) -> Self {
        Self {
            group: true,
            limit: RefreshLimit::Shared(times),
            price: RefreshPrice::Fixed(0),
        }
    }

    /// 设置本轮刷新的金币计价规则。
    pub fn priced(mut self, price: RefreshPrice) -> Self {
        self.price = price;
        self
    }
}

/// 一次可用刷新的报价。可支付性由提交时的局面决定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefreshQuote {
    /// 本次应付金币。
    pub price: u32,
    /// 成功后该格或整组的剩余额度，`None` 表示不限次数。
    pub remaining_after: Option<u32>,
}

impl RefreshQuote {
    /// 按当前可用金币核实支付能力，便于抽取新候选前排除余额不足。
    pub fn check_balance(self, balance: u32) -> Result<(), ChoiceError> {
        if balance < self.price {
            return Err(ChoiceError::InsufficientCoins {
                price: self.price,
                balance,
            });
        }
        Ok(())
    }
}

/// 刷新被拒绝的原因。失败时保留余额、本轮候选与计数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceError {
    /// 一轮至少展示一格。
    Empty,
    /// 刷新范围与本轮规则不同。
    WrongScope,
    /// 候选下标越界。
    UnknownSlot(usize),
    /// 替换后的格数发生变化。
    WrongLength,
    /// 单格刷新修改了其他候选。
    OtherSlotChanged(usize),
    /// 当前额度已用完。
    Spent,
    /// 有偿刷新需要传入当前局面。
    MissingRun,
    /// 当前金币不足。
    InsufficientCoins {
        /// 此次刷新应付的金币。
        price: u32,
        /// 检查时可用于刷新的金币。
        balance: u32,
    },
}

/// 一份有限额度。追加选择在排程时确定次数，展示前后都由路线持有同一份额度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RefreshBudget(u32);

impl RefreshBudget {
    pub(crate) fn new(times: u32) -> Self {
        Self(times)
    }

    pub(crate) fn remaining(self) -> u32 {
        self.0
    }

    pub(crate) fn spend(&mut self) -> bool {
        let available = self.0 > 0;
        self.0 = self.0.saturating_sub(1);
        available
    }
}

#[derive(Clone, Debug)]
enum Budgets {
    PerSlot(Box<[RefreshBudget]>),
    Shared(RefreshBudget),
    Unlimited,
}

/// 候选和刷新状态。数组保留其固定长度，动态候选可用 `Box<[T]>` 或 `Arc<[T]>`。
///
/// 仅保存已展示的一组。分叉复制保留当前次数，后续刷新各自生效。
#[derive(Clone, Debug)]
pub struct ChoiceState<C> {
    options: C,
    group: bool,
    price: RefreshPrice,
    used: u32,
    prepaid: u32,
    budgets: Budgets,
}

impl<C> ChoiceState<C> {
    /// 按显示顺序创建待选。空候选返回 [ChoiceError::Empty]。
    pub fn new<T>(options: C, rule: RefreshRule) -> Result<Self, ChoiceError>
    where
        C: AsRef<[T]>,
    {
        let len = options.as_ref().len();
        if len == 0 {
            return Err(ChoiceError::Empty);
        }
        let budgets = match rule.limit {
            RefreshLimit::PerSlot(n) => {
                Budgets::PerSlot(vec![RefreshBudget::new(n); len].into_boxed_slice())
            }
            RefreshLimit::Shared(n) => Budgets::Shared(RefreshBudget::new(n)),
            RefreshLimit::Unlimited => Budgets::Unlimited,
        };
        Ok(Self {
            options,
            group: rule.group,
            price: rule.price,
            used: 0,
            prepaid: 0,
            budgets,
        })
    }

    // 优先使用本轮自带的免费次数，额外额度将后续计价档位顺延。
    pub(crate) fn with_free_refreshes(mut self, credits: u32) -> Self {
        self.prepaid = credits;
        self
    }

    pub(crate) fn uses_credit(&self) -> bool {
        self.prepaid > 0 && self.price.at(self.used) > 0 && self.price() == 0
    }

    /// 读取当前一组候选。
    pub fn options(&self) -> &C {
        &self.options
    }

    /// 本轮成功刷新次数，每次整组刷新计一次。计数在 `u32::MAX` 饱和，无限刷新仍可继续。
    pub fn used(&self) -> u32 {
        self.used
    }

    /// 按本轮已用次数返回下一次刷新单价。可用性通过 [Self::preview] 检查。
    pub fn price(&self) -> u32 {
        self.price.with_credits(self.used, self.prepaid)
    }

    pub(crate) fn price_after_refresh(&self) -> u32 {
        self.price
            .with_credits(self.used.saturating_add(1), self.prepaid)
    }

    /// 查询该格目前能使用的次数。共享额度时，各格返回同一个余额。
    pub fn remaining<T>(&self, slot: usize) -> Result<Option<u32>, ChoiceError>
    where
        C: AsRef<[T]>,
    {
        if slot >= self.options.as_ref().len() {
            return Err(ChoiceError::UnknownSlot(slot));
        }
        Ok(self.remaining_at(slot))
    }

    pub(crate) fn remaining_at(&self, slot: usize) -> Option<u32> {
        match &self.budgets {
            Budgets::PerSlot(slots) => Some(slots[slot].remaining()),
            Budgets::Shared(budget) => Some(budget.remaining()),
            Budgets::Unlimited => None,
        }
    }

    /// 在抽取新候选前检查范围、额度和本次报价。保留全部进度。
    pub fn preview<T>(&self, target: RefreshTarget) -> Result<RefreshQuote, ChoiceError>
    where
        C: AsRef<[T]>,
    {
        let slot = match (target, self.group) {
            (RefreshTarget::Slot(i), false) => i,
            (RefreshTarget::All, true) => 0,
            _ => return Err(ChoiceError::WrongScope),
        };
        let remaining_after = match self.remaining(slot)? {
            Some(0) => return Err(ChoiceError::Spent),
            n => n.map(|n| n - 1),
        };
        Ok(RefreshQuote {
            price: self.price(),
            remaining_after,
        })
    }

    /// 提交玩法已校验资格和品质的整组结果，返回本次报价。
    ///
    /// 有偿刷新传入当前局面，扣费计入实际消费。免费刷新可在开局前传 `None`。
    /// 范围、次数、长度、保留格或余额不符时，修正输入后可重试。
    pub fn refresh<T: PartialEq>(
        &mut self,
        target: RefreshTarget,
        next: C,
        run: Option<&mut RunState>,
    ) -> Result<RefreshQuote, ChoiceError>
    where
        C: AsRef<[T]>,
    {
        let quote = self.preview(target)?;
        let current = self.options.as_ref();
        if next.as_ref().len() != current.len() {
            return Err(ChoiceError::WrongLength);
        }
        if let RefreshTarget::Slot(slot) = target {
            for (i, (old, replacement)) in current.iter().zip(next.as_ref()).enumerate() {
                if i != slot && old != replacement {
                    return Err(ChoiceError::OtherSlotChanged(i));
                }
            }
        }
        if quote.price > 0 {
            let run = run.ok_or(ChoiceError::MissingRun)?;
            quote.check_balance(run.economy.coins())?;
            run.pay_checked(quote.price);
        }
        match (&mut self.budgets, target) {
            (Budgets::PerSlot(slots), RefreshTarget::Slot(slot)) => {
                slots[slot].spend();
            }
            (Budgets::Shared(budget), _) => {
                budget.spend();
            }
            _ => {}
        }
        self.used = self.used.saturating_add(1);
        self.options = next;
        Ok(quote)
    }
}
