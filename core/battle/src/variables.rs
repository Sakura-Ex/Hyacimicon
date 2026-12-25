//! 内容装配用的字段声明。生成的结构体只持有本场变量句柄。

use crate::{
    expression::Expression,
    model::{Effect, Target},
};

/// 把一组声明接入现有的角色或光锥安装上下文。
///
/// 同一持有者内，安装端负责限定名称并拒绝已有初值。安装失败时由阵容事务回滚。
pub trait VariableRegistrar {
    /// 登记经过校验的初值，返回表达式与快照共同使用的完整键。
    fn variable(&mut self, name: &'static str, initial: f64) -> Result<String, String>;
}

/// 装配期取得的完整场景键。读取时的单位由求值上下文决定，句柄不绑定单位实例。
pub struct BoundVariable(String);

impl BoundVariable {
    /// 在当前求值单位上读取，变量缺失时由引擎报告错误。
    pub fn read(&self) -> Expression {
        Expression::Variable {
            key: self.0.clone(),
        }
    }

    /// 读取可选变量，缺失时返回指定值。
    pub fn read_or(&self, default: f64) -> Expression {
        Expression::VariableOrDefault {
            key: self.0.clone(),
            default,
        }
    }

    /// 生成写入自身的效果，安装阶段不会执行该效果。
    pub fn set(&self, value: Expression) -> Effect {
        Effect::SetDynamicValue {
            key: self.0.clone(),
            value,
            target: Target::SelfUnit,
        }
    }
}

/// 一次装配使用的观测名称和初值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VariableDefinition {
    /// 场景和快照中使用的局部名。
    pub name: &'static str,
    /// 本次安装使用的初始数值。
    pub initial: f64,
}

impl VariableDefinition {
    /// 将一个字段交给所属内容的安装上下文。初值必须是有限数值。
    pub fn bind(self, setup: &mut impl VariableRegistrar) -> Result<BoundVariable, String> {
        if self.name.trim().is_empty() || !self.initial.is_finite() {
            return Err(format!("invalid variable {:?}", self.name));
        }
        setup.variable(self.name, self.initial).map(BoundVariable)
    }
}

/// 声明可跨技能文件共享的变量集合。可选参数由安装函数传入，按声明顺序绑定。
///
/// ```
/// use battle_core::variables;
/// variables! {
///     pub Vars {
///         stacks = 0.;
///         turns as "remaining" = 2.;
///     }
/// }
/// assert_eq!(Vars::DEFINITIONS[1].name, "remaining");
/// assert_eq!(Vars::DEFINITIONS[1].initial, 2.);
/// ```
///
/// `prefix` 统一补上声明的名称前缀。`as` 指定完整名称，覆盖前缀和默认字段名。
/// 带参数的初值由 `definitions` 或 `bind` 计算，表达式应避免副作用。
/// 绑定按声明顺序进行。失败时已登记的字段由调用方的装配事务回滚。
///
/// ```
/// use battle_core::variables;
/// variables! {
///     pub Vars(can_save: bool) prefix "mydei." {
///         saves = if can_save { 3. } else { 0. };
///         charge = 0.;
///     }
/// }
/// assert_eq!(Vars::NAMES, ["mydei.saves", "mydei.charge"]);
/// assert_eq!(Vars::definitions(true)[0].initial, 3.);
/// assert_eq!(Vars::definitions(false)[0].initial, 0.);
/// ```
///
/// 跨模块引用的字段名由编译器检查。
///
/// ```compile_fail,E0609
/// use battle_core::variables;
/// variables! { pub Vars { stacks = 0.; } }
/// fn skill(vars: &Vars) {
///     let _ = vars.stack.read();
/// }
/// ```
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
