//! 角色在组装时用不同类型声明变量、动作和修饰。场景沿用原名，
//! 引擎按持有者、动作表或本场修饰表解析编号。

#[cfg(feature = "roster")]
macro_rules! character_key {
    ($(#[$doc:meta])* $key:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
        pub(crate) struct $key(&'static str);

        impl $key {
            /// 用场景已有的名称声明角色常量。运行时编号由建场时的表决定。
            pub(crate) const fn new(name: &'static str) -> Self {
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
pub(crate) struct VariableKey {
    slot: super::performers::ResourceId,
    name: &'static str,
}

impl VariableKey {
    /// 按角色本地编号声明变量，同一持有者内的编号和名称分别唯一。
    #[cfg(any(feature = "roster", test))]
    pub(crate) const fn new(slot: u8, name: &'static str) -> Self {
        Self {
            slot: super::performers::ResourceId::new(slot),
            name,
        }
    }

    /// 返回本地数值槽下标，须与持有者登记的键一起核对。
    pub(crate) const fn index(self) -> usize {
        self.slot.index()
    }

    /// 返回旧表达式、场景初值和观测使用的名称。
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

#[cfg(feature = "roster")]
character_key!(
    /// 角色动作。引擎在当前行动者的动作表内按声明顺序筛选同名候选。
    ActionKey
);
#[cfg(feature = "roster")]
character_key!(
    /// 修饰定义。引擎按本场编号查找定义，施加者由具体实例记录。
    ModifierKey
);
#[cfg(feature = "roster")]
character_key!(
    /// 关联计时条。持有者用同一名称读取剩余行动值并匹配到期事件。
    TimerKey
);
