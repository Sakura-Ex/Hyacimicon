//! 角色在组装时用不同类型声明变量、动作和修饰。场景沿用原名，
//! 引擎按持有者、动作表或本场修饰表解析编号。

macro_rules! character_key {
    ($(#[$doc:meta])* $key:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
        pub struct $key(&'static str);

        impl $key {
            /// 用场景已有的名称声明角色常量。运行时编号由建场时的表决定。
            pub const fn new(name: &'static str) -> Self {
                Self(name)
            }

            /// 返回组装、事件匹配与观测共用的原名。
            pub(crate) const fn name(self) -> &'static str {
                self.0
            }
        }

        impl AsRef<str> for $key {
            fn as_ref(&self) -> &str {
                self.name()
            }
        }

        impl From<$key> for String {
            fn from(key: $key) -> Self {
                key.name().to_owned()
            }
        }
    };
}

/// 角色私有变量。槽号以持有者为单位，名称用于跨角色访问和场景观测。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VariableKey {
    slot: crate::variables::VariableId,
    name: &'static str,
}

impl VariableKey {
    /// 按角色本地编号声明变量，同一持有者内的编号和名称分别唯一。
    pub const fn new(slot: u16, name: &'static str) -> Self {
        Self {
            slot: crate::variables::VariableId::new(slot),
            name,
        }
    }

    /// 返回局部编号。开启 diagnostics 后持久变量读写会核对登记名，临时帧沿用槽号。
    pub fn id(self) -> crate::variables::VariableId {
        self.slot.bind_name(self.name)
    }

    pub(crate) const fn index(self) -> usize {
        self.slot.index()
    }

    /// 当前求值单位须已登记此字段。开启 diagnostics 后同时核对该槽的登记名。
    pub fn read(self) -> crate::expression::Expression {
        crate::expression::Expression::LocalVariable { id: self.id() }
    }

    /// 字段已登记且尚未赋值时返回默认值。未登记的槽仍报错。
    pub fn read_or(self, default: f64) -> crate::expression::Expression {
        crate::expression::Expression::LocalVariableOrDefault {
            id: self.id(),
            default,
        }
    }

    /// 写入施放者自己的槽位，执行时检查计时条占用和资源上限。
    pub fn set(self, value: crate::expression::Expression) -> super::Effect {
        super::Effect::SetLocalVariable {
            id: self.id(),
            value,
        }
    }

    /// 装配时用于绑定场景初值、跨单位访问和结果投影。
    pub(crate) const fn name(self) -> &'static str {
        self.name
    }
}

impl AsRef<str> for VariableKey {
    fn as_ref(&self) -> &str {
        self.name()
    }
}

impl From<VariableKey> for String {
    fn from(key: VariableKey) -> Self {
        key.name().to_owned()
    }
}

character_key!(
    /// 角色动作。引擎在当前行动者的动作表内按声明顺序筛选同名候选。
    ActionKey
);
character_key!(
    /// 修饰定义。引擎按本场编号查找定义，施加者由具体实例记录。
    ModifierKey
);
character_key!(
    /// 关联计时条。持有者用同一名称读取剩余行动值并匹配到期事件。
    TimerKey
);

impl From<TimerKey> for crate::variables::ValueKey {
    fn from(key: TimerKey) -> Self {
        key.name().into()
    }
}
