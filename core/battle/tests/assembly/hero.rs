//! 一个角色只绑定一次，两个动作分别在子模块中实现。
use super::*;

mod basic;
mod skill;

variables! {
    pub(super) Variables {
        count = 1.;
        /// 普攻和战技都记录本次使用的值。
        recorded = 0.;
    }
}

struct Hero {
    vars: Variables,
}

pub(super) fn install(setup: &mut UnitSetup<'_>) -> Result<Vec<Action>, String> {
    let hero = Hero {
        vars: Variables::bind(setup)?,
    };
    Ok(vec![hero.basic(), hero.skill()])
}
