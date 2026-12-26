//! 装配时为每个参战实例登记持久变量，供动作和监听器在战斗中读写。
//!
//! 用 [`variables!`](crate::variables!) 声明字段，把 [`Mechanics::variables_for`] 返回的
//! 登记器传给生成的 `bind`。将 [`BoundVariable::read`] 生成的表达式交给效果，
//! 引擎执行效果时才读取当前值。
//!
//! ```
//! use battle_core::{model::{Effect, Mechanics}, variables};
//!
//! variables! {
//!     Skill prefix "skill." {
//!         stacks = 0.0;
//!         limit = 3.0;
//!     }
//! }
//! let mut rules = Mechanics::default();
//! let skill = Skill::bind(&mut rules.variables_for("actor")).unwrap();
//! let fill = skill.stacks.set(skill.limit.read());
//! assert!(matches!(fill, Effect::SetLocalVariable { id, .. } if id == skill.stacks.id()));
//! assert_eq!(rules.dynamic_values["actor"]["skill.stacks"], 0.0);
//! ```
//!
//! 同一持有者的各个来源共用名称和编号空间。分支复制相同布局时可沿用句柄，
//! 各分支独立更新数值。重新装配时重新绑定，跨单位按名称读取用 [`Expression::TargetVariable`]。

use crate::{
    expression::Expression,
    model::{Effect, Mechanics, VariableKey},
};
use std::{collections::BTreeMap, sync::Arc};

/// 持有者布局内从零开始的编号。不同持有者独立分配和解析编号。
///
/// 编号只记录槽号。两个单位的编号相等时，对应的字段仍可能不同。
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
pub struct VariableId(u16);

impl VariableId {
    /// 从显式槽号构造编号。运行时读写会检查该槽是否已登记。
    pub const fn new(slot: u16) -> Self {
        Self(slot)
    }

    /// 返回本地槽数组的下标。
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// 场景和运行分支共享持有者的布局。追加声明时按需复制索引，名称继续共享。
#[derive(Clone, Debug, Default)]
pub(crate) struct VariableLayout(Arc<Slots>);

/// 同一名称由顺序表和反向索引共享。空位留给后续声明，缺少初值的已登记槽仍保留名称。
#[derive(Clone, Debug, Default)]
struct Slots {
    names: Vec<Option<Arc<str>>>,
    ids: BTreeMap<Arc<str>, VariableId>,
    next: usize,
}

impl VariableLayout {
    /// 返回含预留空位的槽数组长度。
    pub(crate) fn len(&self) -> usize {
        self.0.names.len()
    }

    /// 取已登记槽的观测名。
    pub(crate) fn name(&self, index: usize) -> Option<&str> {
        self.0.names.get(index)?.as_deref()
    }

    /// 为名称访问定位本持有者的槽号。
    pub(crate) fn id(&self, name: &str) -> Option<VariableId> {
        self.0.ids.get(name).copied()
    }

    /// 显式槽与自动分配共用冲突检查。游标始终指向最小可用编号。
    fn register(&mut self, index: usize, name: &str) -> Result<VariableId, String> {
        let id = VariableId::new(u16::try_from(index).map_err(|_| "too many local variables")?);
        if name.trim().is_empty() || self.name(index).is_some() || self.0.ids.contains_key(name) {
            return Err(format!(
                "invalid or duplicate local variable {index}/{name:?}"
            ));
        }
        let slots = Arc::make_mut(&mut self.0);
        let name = Arc::<str>::from(name);
        if index >= slots.names.len() {
            slots.names.resize(index + 1, None);
        }
        slots.names[index] = Some(name.clone());
        slots.ids.insert(name, id);
        while slots.names.get(slots.next).is_some_and(Option::is_some) {
            slots.next += 1;
        }
        Ok(id)
    }
}

/// 回放按编号保存名称，空位编码为 null，反向索引在读取时重建。
#[cfg(feature = "diagnostics")]
impl serde::Serialize for VariableLayout {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.names.iter().map(Option::as_deref))
    }
}

#[cfg(feature = "diagnostics")]
impl<'de> serde::Deserialize<'de> for VariableLayout {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let names = Vec::<Option<String>>::deserialize(deserializer)?;
        if names.len() > usize::from(u16::MAX) + 1 {
            return Err(D::Error::custom("too many local variables"));
        }
        let mut layout = Self::default();
        for (index, name) in names.into_iter().enumerate() {
            if let Some(name) = name {
                layout.register(index, &name).map_err(D::Error::custom)?;
            }
        }
        Ok(layout)
    }
}

struct OwnerVariables<'a> {
    mechanics: &'a mut Mechanics,
    owner: &'a str,
}

impl VariableRegistrar for OwnerVariables<'_> {
    fn variable(&mut self, name: &str, initial: f64) -> Result<VariableId, String> {
        let owner = self.owner;
        if owner.trim().is_empty() || name.trim().is_empty() || !initial.is_finite() {
            return Err(format!("invalid variable {owner:?}/{name:?}"));
        }
        let values = &mut self.mechanics.dynamic_values;
        if values
            .get(owner)
            .is_some_and(|entries| entries.contains_key(name))
        {
            return Err(format!("duplicate variable {owner:?}/{name:?}"));
        }
        let layout = self
            .mechanics
            .variable_keys
            .entry(owner.to_owned())
            .or_default();
        let index = layout.0.next;
        let id = layout.register(index, name)?;
        values
            .entry(owner.to_owned())
            .or_default()
            .insert(name.to_owned(), initial);
        Ok(id)
    }
}

impl Mechanics {
    /// 按指定槽号登记变量名，适用于已有固定编号的场景。
    ///
    /// 可在 [`Self::dynamic_values`] 中按持有者和变量名提供初值。省略初值时槽位为空，
    /// 写入零则会读到零。持有者或名称为空白、同一持有者下槽号或名称重复时，
    /// 返回错误并保留已有登记。修正冲突后可重试。
    ///
    /// ```
    /// use battle_core::{model::{Mechanics, VariableKey}, variables::VariableRegistrar};
    ///
    /// let mut rules = Mechanics::default();
    /// rules.register_variable_key("a", VariableKey::new(0, "limit")).unwrap();
    /// assert!(rules.register_variable_key("a", VariableKey::new(0, "other")).is_err());
    /// let a = rules.variables_for("a").variable("count", 0.0).unwrap();
    /// let b = rules.variables_for("b").variable("count", 0.0).unwrap();
    /// assert_eq!((a.index(), b.index()), (1, 0));
    /// ```
    pub fn register_variable_key(&mut self, owner: &str, key: VariableKey) -> Result<(), String> {
        if owner.trim().is_empty() || key.name().trim().is_empty() {
            return Err(format!("invalid variable {owner:?}/{key:?}"));
        }
        self.variable_keys
            .entry(owner.to_owned())
            .or_default()
            .register(key.index(), key.name())?;
        Ok(())
    }

    /// 创建持有者的变量登记器。多次绑定沿用已有布局，跳过显式占用的槽号。
    ///
    /// `owner` 使用参战实例 ID。每次调用 [`VariableRegistrar::variable`] 时才检查输入，
    /// 分配最小空闲槽号，并把初值写入 [`Self::dynamic_values`]。空白 ID 或名称、
    /// 非有限初值、已有同名初值或登记、全部 65536 个槽位用尽都会使本次登记失败。
    pub fn variables_for<'a>(&'a mut self, owner: &'a str) -> impl VariableRegistrar + 'a {
        OwnerVariables {
            mechanics: self,
            owner,
        }
    }
}

/// 装配上下文通过此接口为同一持有者分配变量编号。
///
/// [`variables!`](crate::variables!) 生成的 `bind` 按声明顺序为每个字段调用一次
/// [`Self::variable`]，遇到首个错误就停止。实现方应检查名称冲突并保存名称、编号和初值的对应关系。
/// 多字段绑定失败时，由调用方回滚已登记的字段或丢弃本次装配副本后重试。
///
/// ```
/// # use battle_core::{model::Mechanics, variables};
/// variables! { Pair { first = 1.0; second as "first" = 2.0; } }
/// let mut draft = Mechanics::default();
/// assert!(Pair::bind(&mut draft.variables_for("actor")).is_err());
/// assert_eq!(draft.dynamic_values["actor"]["first"], 1.0);
/// ```
pub trait VariableRegistrar {
    /// 登记名称和初值，返回本持有者内唯一的编号。
    fn variable(&mut self, name: &str, initial: f64) -> Result<VariableId, String>;
}

/// 装配时分配的局部句柄。动作和监听器可以复用同一编号。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BoundVariable(VariableId);

impl BoundVariable {
    /// 返回声明在持有者布局中的编号。
    pub const fn id(&self) -> VariableId {
        self.0
    }

    /// 在当前求值单位上读取，缺值或编号未登记时报告错误。
    pub fn read(&self) -> Expression {
        Expression::LocalVariable { id: self.0 }
    }

    /// 已登记的槽暂时缺值时使用默认值，未登记的编号仍报错。
    ///
    /// 默认值仅参与本次求值，已有的零值会保留。单独调用 [`Expression::evaluate`]
    /// 缺少持有者布局，即使给出默认值也会失败。
    pub fn read_or(&self, default: f64) -> Expression {
        Expression::LocalVariableOrDefault {
            id: self.0,
            default,
        }
    }

    /// 生成写入施放者自身局部槽的效果。
    ///
    /// 执行时先以施放者为求值单位计算 `value`，因此可读到写入前的旧值。
    /// 动态终结技余额受资源上限约束。活动计时器须用 `SetTimer` 修改。
    /// 求值失败、槽号未登记或尝试写入活动计时器时，此次写入失败。
    pub fn set(&self, value: Expression) -> Effect {
        Effect::SetLocalVariable { id: self.0, value }
    }
}

/// 一次装配使用的观测名称和初值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VariableDefinition {
    /// 场景和快照中使用的局部名，同一持有者内须唯一且不能全为空白。
    pub name: &'static str,
    /// 本次安装使用的有限初值。零表示已有值。
    pub initial: f64,
}

impl VariableDefinition {
    /// 将一个字段交给所属内容的安装上下文。初值必须是有限数值。
    ///
    /// 空白名称或非有限初值会在调用登记器前被拒绝。其余错误由登记器返回。
    pub fn bind(self, setup: &mut impl VariableRegistrar) -> Result<BoundVariable, String> {
        if self.name.trim().is_empty() || !self.initial.is_finite() {
            return Err(format!("invalid variable {:?}", self.name));
        }
        setup.variable(self.name, self.initial).map(BoundVariable)
    }
}

/// 声明可跨技能文件共享的变量集合，装配时按声明顺序绑定。
///
/// 类型名之前可写可见性，之后可写参数列表和 `prefix "前缀"`。每个字段写成
/// `字段名 = 初值;` 或 `字段名 as "完整名称" = 初值;`。生成的同名结构体含公开的
/// [`BoundVariable`](crate::variables::BoundVariable) 字段，字段上的文档会一并保留。
/// 类型名在当前模块内、字段名在结构体内须唯一。为该类型扩展方法时，
/// 请避开生成的 `bind`、`definitions`、`NAMES` 和固定初值版本的 `DEFINITIONS`。
///
/// 省略参数列表时初值须能在常量上下文求值，可用 `DEFINITIONS` 直接查看声明。
///
/// ```
/// use battle_core::variables;
/// variables! {
///     pub Vars {
///         stacks = 0.;
///     }
/// }
/// fn skill(vars: &Vars) {
///     let _ = vars.stacks.read();
/// }
/// assert_eq!(Vars::DEFINITIONS[0].name, "stacks");
/// ```
///
/// 字段名拼错时编译失败。
///
/// ```compile_fail,E0609
/// use battle_core::variables;
/// variables! { pub Vars { stacks = 0.; } }
/// fn skill(vars: &Vars) {
///     let _ = vars.stack.read();
/// }
/// assert_eq!(Vars::DEFINITIONS[0].name, "stacks");
/// ```
///
/// `NAMES` 按声明顺序列出名称。`prefix` 直接拼接字段名，分隔符写在前缀里；
/// `as` 指定完整名称。带参数列表时用 `definitions(参数…)` 查看初值。
/// 每次 `bind(登记器, 参数…)` 先计算全部初值，再逐项登记。
/// 最终名称重复会在登记时失败，已登记的字段由调用方的装配事务回滚。
///
/// ```
/// use battle_core::variables;
/// variables! {
///     pub Vars(can_save: bool) prefix "mydei." {
///         saves = if can_save { 3. } else { 0. };
///         charge as "energy" = 0.;
///     }
/// }
/// assert_eq!(Vars::NAMES, ["mydei.saves", "energy"]);
/// assert_eq!(Vars::definitions(true)[0].initial, 3.);
/// assert_eq!(Vars::definitions(false)[0].initial, 0.);
/// ```
///
/// 同一持有者需要多组字段时，为各组选择不同前缀，并核对所有显式名称。
#[macro_export]
macro_rules! variables {
    ($vis:vis $name:ident $(prefix $prefix:literal)? { $($fields:tt)+ }) => {
        $crate::variables! { @generate [const] [concat!($($prefix)?)] $vis $name() { $($fields)+ } }
        impl $name {
            /// 固定初值的声明无需装配参数即可枚举。
            pub const DEFINITIONS: [$crate::variables::VariableDefinition; Self::NAMES.len()] =
                Self::definitions();
        }
    };
    ($vis:vis $name:ident ($($args:tt)*) $(prefix $prefix:literal)? { $($fields:tt)+ }) => {
        $crate::variables! { @generate [] [concat!($($prefix)?)] $vis $name($($args)*) { $($fields)+ } }
    };
    (@generate [$($qualifier:tt)*] [$prefix:expr] $vis:vis $name:ident ($($arg:ident : $ty:ty),* $(,)?) {
        $($(#[doc = $doc:literal])* $field:ident $(as $stable:literal)? = $initial:expr;)+
    }) => {
        /// 当前内容安装时绑定的全部变量句柄。
        $vis struct $name {
            $($(#[doc = $doc])* pub $field: $crate::variables::BoundVariable,)+
        }
        impl $name {
            /// 声明名清单。安装上下文可在绑定时追加作用域前缀。
            pub const NAMES: &'static [&'static str] = &[
                $($crate::variables!(@name [$prefix] $field $($stable)?),)+
            ];

            /// 计算本次装配的完整声明，不登记到场景。
            pub $($qualifier)* fn definitions($($arg: $ty),*)
                -> [$crate::variables::VariableDefinition; Self::NAMES.len()] {
                [$($crate::variables::VariableDefinition {
                    name: $crate::variables!(@name [$prefix] $field $($stable)?),
                    initial: $initial,
                },)+]
            }

            /// 按内容来源分配变量，返回可供动作和监听器复用的句柄集合。
            pub fn bind(setup: &mut impl $crate::variables::VariableRegistrar, $($arg: $ty),*)
                -> ::core::result::Result<Self, ::std::string::String> {
                let definitions = $crate::variables!(@values [$($qualifier)*] $($arg),*);
                let [$($field,)+] = definitions;
                ::core::result::Result::Ok(Self {
                    $($field: $field.bind(setup)?,)+
                })
            }
        }
    };
    (@values [const]) => { Self::DEFINITIONS };
    (@values [] $($arg:ident),*) => { Self::definitions($($arg),*) };
    (@name [$prefix:expr] $field:ident) => { concat!($prefix, stringify!($field)) };
    (@name [$prefix:expr] $field:ident $stable:literal) => { $stable };
}
