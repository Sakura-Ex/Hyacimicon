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
//!     Skill {
//!         stacks as "skill.stacks" = 0.0;
//!         limit as "skill.limit" = 3.0;
//!     }
//! }
//! let mut rules = Mechanics::default();
//! let skill = Skill::bind(&mut rules.variables_for(battle_core::model::UnitId(0))).unwrap();
//! let fill = skill.stacks.set(skill.limit.read());
//! assert!(matches!(fill, Effect::SetLocalVariable { id, .. } if id == skill.stacks.id()));
//! assert_eq!(rules.dynamic_values[&battle_core::model::UnitId(0)][&"skill.stacks".into()], 0.0);
//! ```
//!
//! 装配时将声明名转换为 [`ValueKey`]，再为每个持有者分配局部 [`VariableId`]。
//! 同一持有者的各个来源共用编号空间。分支复制相同布局时可沿用句柄，各分支独立更新数值。
//! 重新装配时重新绑定。跨单位读取时将装配好的键传给 [`Expression::TargetVariable`]。

mod value_key;
pub use value_key::ValueKey;

use crate::{
    expression::Expression,
    model::{Effect, Mechanics, UnitId, VariableKey},
};
use std::{collections::BTreeMap, sync::Arc};

/// 持有者布局内从零开始的编号。不同持有者独立分配和解析编号。
///
/// 开启 `diagnostics` 时，绑定的持久变量还携带登记名的摘要。读写时按当前
/// 求值单位核对槽号和字段，因此同名同槽的不同形态可以复用动作。
/// 诊断输入接受数字槽号或含 `slot` 和 `field` 的绑定编号。资源、表达式和效果共用这一格式。
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
pub struct VariableId(SlotId);

// 保留显式编号的数字回放格式。诊断句柄取 ValueKey 摘要的前 96 位，
// 连同槽号和枚举标记共 16 字节，求值时无需重新计算摘要。
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize), serde(untagged))]
enum SlotId {
    Explicit(u16),
    #[cfg(feature = "diagnostics")]
    Bound(BoundSlot),
}

#[cfg(feature = "diagnostics")]
#[derive(
    Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
#[serde(deny_unknown_fields)]
struct BoundSlot {
    slot: u16,
    field: [u8; 12],
}

#[cfg(feature = "diagnostics")]
impl<'de> serde::Deserialize<'de> for SlotId {
    // 先按输入形状区分数字与绑定对象，保留字段缺失、重复或多余的具体原因。
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        use serde::de::{value::MapAccessDeserializer, Error, MapAccess, Unexpected, Visitor};
        struct Slot;
        impl<'de> Visitor<'de> for Slot {
            type Value = SlotId;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a u16 slot number or a binding with `slot` and `field`")
            }

            fn visit_u64<E: Error>(self, slot: u64) -> Result<SlotId, E> {
                u16::try_from(slot)
                    .map(SlotId::Explicit)
                    .map_err(|_| E::invalid_value(Unexpected::Unsigned(slot), &self))
            }

            fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<SlotId, M::Error> {
                serde::Deserialize::deserialize(MapAccessDeserializer::new(map)).map(SlotId::Bound)
            }
        }
        input.deserialize_any(Slot)
    }
}

impl VariableId {
    /// 从显式槽号构造编号。持久变量读写时检查登记状态，显式编号没有预期字段名。
    pub const fn new(slot: u16) -> Self {
        Self(SlotId::Explicit(slot))
    }

    /// 返回本地槽数组的下标。
    pub const fn index(self) -> usize {
        match self.0 {
            SlotId::Explicit(slot) => slot as usize,
            #[cfg(feature = "diagnostics")]
            SlotId::Bound(bound) => bound.slot as usize,
        }
    }

    #[cfg(feature = "diagnostics")]
    fn bind_key(self, key: &ValueKey) -> Self {
        Self(SlotId::Bound(BoundSlot {
            slot: self.index() as u16,
            field: key.field_identity(),
        }))
    }

    /// 预留跳过的槽，临时帧和持久变量布局按同一局部编号寻址。
    pub(crate) fn write_slot<T>(self, slots: &mut Vec<Option<T>>, value: T) {
        let index = self.index();
        if index >= slots.len() {
            slots.resize_with(index + 1, || None);
        }
        slots[index] = Some(value);
    }

    pub(crate) fn bind_name(self, name: &'static str) -> Self {
        // 登记器可能已加上装备等来源的前缀，优先保留最终登记名。
        #[cfg(feature = "diagnostics")]
        if matches!(self.0, SlotId::Explicit(_)) {
            return self.bind_key(&ValueKey::from(name));
        }
        #[cfg(not(feature = "diagnostics"))]
        let _ = name;
        self
    }

    /// 持久变量按实际持有者的布局解析。建场和战斗求值共用同一检查。
    pub(crate) fn registered_key(
        self,
        layout: Option<&VariableLayout>,
    ) -> Result<&ValueKey, String> {
        let index = self.index();
        let key = layout
            .and_then(|l| l.key(index))
            .ok_or_else(|| format!("unregistered local variable {index}"))?;
        #[cfg(feature = "diagnostics")]
        if let SlotId::Bound(BoundSlot { slot, field }) = self.0 {
            if field != key.field_identity() {
                return Err(format!(
                    "local variable {slot} field mismatch: found {key:?}, expected {field:02x?}"
                ));
            }
        }
        Ok(key)
    }
}

/// 场景和运行分支共享持有者的布局。追加声明时按需复制槽表和反向索引。
#[derive(Clone, Debug, Default)]
pub(crate) struct VariableLayout(Arc<Slots>);

/// 槽表按局部编号保存变量键，反向索引供跨单位访问时定位目标持有者的槽号。
/// 空位留给后续声明。已登记的槽即使暂时缺值，也保留键和编号的对应关系。
#[derive(Clone, Debug, Default)]
struct Slots {
    keys: Vec<Option<ValueKey>>,
    ids: BTreeMap<ValueKey, VariableId>,
    /// 从零开始的第一个空位，等于槽表长度时从末尾追加。
    next: usize,
}

impl VariableLayout {
    /// 返回含预留空位的槽数组长度。
    pub(crate) fn len(&self) -> usize {
        self.0.keys.len()
    }

    /// 返回已登记槽的变量键。下标越界和预留空位都返回 `None`。
    pub(crate) fn key(&self, index: usize) -> Option<&ValueKey> {
        self.0.keys.get(index)?.as_ref()
    }

    /// 按变量键查找当前持有者的局部编号，未登记的键返回 `None`。
    pub(crate) fn id(&self, key: &ValueKey) -> Option<VariableId> {
        self.0.ids.get(key).copied()
    }

    /// 显式槽与自动分配共用冲突检查。游标始终指向最小可用编号。
    fn register(&mut self, index: usize, key: ValueKey) -> Result<VariableId, String> {
        let id = VariableId::new(u16::try_from(index).map_err(|_| "too many local variables")?);
        if key.is_empty() || self.key(index).is_some() || self.id(&key).is_some() {
            return Err(format!(
                "invalid or duplicate local variable {index}/{key:?}"
            ));
        }
        let slots = Arc::make_mut(&mut self.0);
        id.write_slot(&mut slots.keys, key.clone());
        slots.ids.insert(key, id);
        while slots.keys.get(slots.next).is_some_and(Option::is_some) {
            slots.next += 1;
        }
        Ok(id)
    }
}

/// 回放按编号保存名称，空位编码为 null，反向索引在读取时重建。
#[cfg(feature = "diagnostics")]
impl serde::Serialize for VariableLayout {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(&self.0.keys)
    }
}

#[cfg(feature = "diagnostics")]
impl<'de> serde::Deserialize<'de> for VariableLayout {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let keys = Vec::<Option<ValueKey>>::deserialize(deserializer)?;
        if keys.len() > usize::from(u16::MAX) + 1 {
            return Err(D::Error::custom("too many local variables"));
        }
        let mut layout = Self::default();
        for (index, key) in keys.into_iter().enumerate() {
            if let Some(key) = key {
                layout.register(index, key).map_err(D::Error::custom)?;
            }
        }
        Ok(layout)
    }
}

struct OwnerVariables<'a> {
    mechanics: &'a mut Mechanics,
    owner: UnitId,
}

impl VariableRegistrar for OwnerVariables<'_> {
    fn variable(&mut self, name: &str, initial: f64) -> Result<VariableId, String> {
        let owner = self.owner;
        if name.trim().is_empty() || !initial.is_finite() {
            return Err(format!("invalid variable {owner:?}/{name:?}"));
        }
        // 装配时转换一次，初值表和局部布局使用同一个键。
        let key = ValueKey::from(name);
        let values = &mut self.mechanics.dynamic_values;
        if values
            .get(&owner)
            .is_some_and(|entries| entries.contains_key(&key))
        {
            return Err(format!("duplicate variable {owner:?}/{name:?}"));
        }
        let layout = self.mechanics.variable_keys.entry(owner).or_default();
        let id = layout.register(layout.0.next, key.clone())?;
        #[cfg(feature = "diagnostics")]
        let id = id.bind_key(&key);
        values.entry(owner).or_default().insert(key, initial);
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
    /// rules.register_variable_key(battle_core::model::UnitId(0), VariableKey::new(0, "limit")).unwrap();
    /// assert!(rules.register_variable_key(battle_core::model::UnitId(0), VariableKey::new(0, "other")).is_err());
    /// let a = rules.variables_for(battle_core::model::UnitId(0)).variable("count", 0.0).unwrap();
    /// let b = rules.variables_for(battle_core::model::UnitId(1)).variable("count", 0.0).unwrap();
    /// assert_eq!((a.index(), b.index()), (1, 0));
    /// ```
    pub fn register_variable_key(&mut self, owner: UnitId, key: VariableKey) -> Result<(), String> {
        if key.name().trim().is_empty() {
            return Err(format!("invalid variable {owner:?}/{key:?}"));
        }
        self.variable_keys
            .entry(owner)
            .or_default()
            .register(key.index(), ValueKey::from(key))?;
        Ok(())
    }

    /// 创建持有者的变量登记器。多次绑定沿用已有布局，跳过显式占用的槽号。
    ///
    /// `owner` 使用参战实例 ID。每次调用 [`VariableRegistrar::variable`] 时才检查输入，
    /// 分配最小空闲槽号，并把初值写入 [`Self::dynamic_values`]。空白 ID 或名称、
    /// 非有限初值、已有同名初值或登记、全部 65536 个槽位用尽都会使本次登记失败。
    pub fn variables_for<'a>(&'a mut self, owner: UnitId) -> impl VariableRegistrar + 'a {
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
/// 给变量名添加来源前缀时，请原样返回 [`Mechanics::variables_for`] 登记器分配的编号，
/// 使诊断校验使用完整登记名。
/// 多字段绑定失败时，由调用方回滚已登记的字段或丢弃本次装配副本后重试。
///
/// ```
/// # use battle_core::{model::Mechanics, variables};
/// variables! { Pair { first = 1.0; second as "first" = 2.0; } }
/// let mut draft = Mechanics::default();
/// assert!(Pair::bind(&mut draft.variables_for(battle_core::model::UnitId(0))).is_err());
/// assert_eq!(draft.dynamic_values[&battle_core::model::UnitId(0)][&"first".into()], 1.0);
/// ```
pub trait VariableRegistrar {
    /// 装配时接收声明名，将其转换为 [`ValueKey`] 并登记初值，返回持有者内唯一的编号。
    /// 同一持有者的运行时读写复用返回的 [`VariableId`] 或 [`BoundVariable`]，无需按名称重复登记。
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
        let id = setup.variable(self.name, self.initial)?;
        Ok(BoundVariable(id.bind_name(self.name)))
    }
}

/// 声明可跨技能文件共享的变量集合，装配时按声明顺序绑定。
///
/// 类型名之前可写可见性，之后可写装配参数列表。每个字段写成
/// `字段名 = 初值;` 或 `字段名 as "完整名称" = 初值;`。生成的同名结构体含公开的
/// [`BoundVariable`] 字段，字段上的文档会一并保留。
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
/// `NAMES` 按声明顺序列出名称。默认使用字段名，`as` 可指定完整名称。
/// 带参数列表时用 `definitions(参数…)` 查看初值。
/// 每次 `bind(登记器, 参数…)` 先计算全部初值，再逐项登记。
/// 最终名称重复会在登记时失败，已登记的字段由调用方的装配事务回滚。
///
/// ```
/// use battle_core::variables;
/// variables! {
///     pub Vars(can_save: bool) {
///         saves as "mydei.saves" = if can_save { 3. } else { 0. };
///         charge as "energy" = 0.;
///     }
/// }
/// assert_eq!(Vars::NAMES, ["mydei.saves", "energy"]);
/// assert_eq!(Vars::definitions(true)[0].initial, 3.);
/// assert_eq!(Vars::definitions(false)[0].initial, 0.);
/// ```
///
/// 同一持有者需要多组同名字段时，用 `as` 为每个字段指定唯一的登记名。
#[macro_export]
macro_rules! variables {
    ($vis:vis $name:ident { $($fields:tt)+ }) => {
        $crate::variables! { @generate [const] $vis $name() { $($fields)+ } }
        impl $name {
            /// 固定初值的声明无需装配参数即可枚举。
            pub const DEFINITIONS: [$crate::variables::VariableDefinition; Self::NAMES.len()] =
                Self::definitions();
        }
    };
    ($vis:vis $name:ident ($($args:tt)*) { $($fields:tt)+ }) => {
        $crate::variables! { @generate [] $vis $name($($args)*) { $($fields)+ } }
    };
    (@generate [$($qualifier:tt)*] $vis:vis $name:ident ($($arg:ident : $ty:ty),* $(,)?) {
        $($(#[doc = $doc:literal])* $field:ident $(as $stable:literal)? = $initial:expr;)+
    }) => {
        /// 当前内容安装时绑定的全部变量句柄。
        $vis struct $name {
            $($(#[doc = $doc])* pub $field: $crate::variables::BoundVariable,)+
        }
        impl $name {
            /// 按字段声明顺序列出传给登记器的名称。
            pub const NAMES: &'static [&'static str] = &[
                $($crate::variables!(@name $field $($stable)?),)+
            ];

            /// 计算本次装配的完整声明，不登记到场景。
            pub $($qualifier)* fn definitions($($arg: $ty),*)
                -> [$crate::variables::VariableDefinition; Self::NAMES.len()] {
                [$($crate::variables::VariableDefinition {
                    name: $crate::variables!(@name $field $($stable)?),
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
    (@name $field:ident) => { stringify!($field) };
    (@name $field:ident $stable:literal) => { $stable };
}

#[test]
fn temporary_frames_address_bound_and_explicit_ids_by_slot() {
    use crate::dynamic_scope::{DynamicScope, ScopeFrames};

    let mut frames = ScopeFrames::default();
    let scope = DynamicScope::Ability;
    let bound = VariableKey::new(2, "count").id();
    let explicit = VariableId::new(2);
    frames.push(crate::model::UnitId(0), scope);
    frames
        .set(crate::model::UnitId(0), scope, bound, 3.)
        .unwrap();
    assert_eq!(
        frames.get(crate::model::UnitId(0), scope, explicit),
        Some(3.)
    );
    frames
        .set(crate::model::UnitId(0), scope, explicit, 4.)
        .unwrap();
    assert_eq!(frames.get(crate::model::UnitId(0), scope, bound), Some(4.));
}

/// 固定规则共用的键在建场时一次性解析。后续执行及会话分支共用同一份键。
pub(crate) struct BuiltinKeys {
    pub equipment_count: ValueKey,
    pub base_combo: ValueKey,
    pub combo: ValueKey,
}

impl BuiltinKeys {
    pub(crate) fn shared() -> &'static Self {
        static KEYS: std::sync::LazyLock<BuiltinKeys> = std::sync::LazyLock::new(|| BuiltinKeys {
            equipment_count: crate::model::CURRENCY_WARS_NORMAL_EQUIPMENT_COUNT.into(),
            base_combo: crate::model::CURRENCY_WARS_BASE_COMBO_RATE.into(),
            combo: crate::model::CURRENCY_WARS_COMBO_RATE.into(),
        });
        &KEYS
    }
}
