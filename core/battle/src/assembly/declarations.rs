//! 内容装配用的字段声明。生成的结构体只持有本场变量句柄。

/// 一次装配使用的观测名称和初值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VariableDefinition {
    /// 场景和快照中使用的局部名。
    pub name: &'static str,
    /// 本次安装使用的初始数值。
    pub initial: f64,
}

/// 声明可跨技能文件共享的变量集合。可选参数由安装函数传入，按声明顺序绑定。
///
/// ```
/// use battle_core::assembly::variables;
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
/// 跨模块引用的字段名由编译器检查。
///
/// ```compile_fail,E0609
/// use battle_core::assembly::variables;
/// variables! { pub Vars { stacks = 0.; } }
/// fn skill(vars: &Vars) {
///     let _ = vars.stack.read();
/// }
/// ```
#[macro_export]
macro_rules! variables {
    ($vis:vis $name:ident { $($fields:tt)+ }) => {
        $crate::variables! { @generate [const] $vis $name() { $($fields)+ } }
        impl $name {
            /// 固定初值的声明无需装配参数即可枚举。
            pub const DEFINITIONS: &'static [$crate::assembly::VariableDefinition] =
                &Self::definitions();
        }
    };
    ($vis:vis $name:ident ($($args:tt)*) { $($fields:tt)+ }) => {
        $crate::variables! { @generate [] $vis $name($($args)*) { $($fields)+ } }
    };
    (@generate [$($qualifier:tt)*] $vis:vis $name:ident ($($arg:ident : $ty:ty),* $(,)?) {
        $($(#[doc = $doc:literal])* $field:ident $(as $stable:literal)? = $initial:expr;)+
    }) => {
        $vis struct $name {
            $($(#[doc = $doc])* pub $field: $crate::assembly::BoundVariable,)+
        }
        impl $name {
            /// 观测名清单，包含没有被技能引用的字段。
            pub const NAMES: &'static [&'static str] = &[
                $($crate::variables!(@name $field $($stable)?),)+
            ];

            /// 计算本次装配的完整声明，不登记到场景。
            pub $($qualifier)* fn definitions($($arg: $ty),*)
                -> [$crate::assembly::VariableDefinition; Self::NAMES.len()] {
                [$($crate::assembly::VariableDefinition {
                    name: $crate::variables!(@name $field $($stable)?),
                    initial: $initial,
                },)+]
            }

            /// 按内容来源分配变量，返回可供动作和监听器复用的句柄集合。
            pub fn bind(setup: &mut $crate::assembly::UnitSetup<'_>, $($arg: $ty),*)
                -> ::core::result::Result<Self, ::std::string::String> {
                let [$($field,)+] = Self::definitions($($arg),*);
                ::core::result::Result::Ok(Self {
                    $($field: setup.variable($field.name, $field.initial)?,)+
                })
            }
        }
    };
    (@name $field:ident) => { stringify!($field) };
    (@name $field:ident $stable:literal) => { $stable };
}
