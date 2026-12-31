//! 安装效果时声明变量，编号随局面复制。槽位在整局内稳定，移除效果时不复用。
#[derive(Clone, Copy, Debug)]
pub(super) struct Variable(usize);

/// 重建同一条规则时按声明顺序取得原有的变量。
#[derive(Clone, Copy, Debug)]
pub(super) struct VariableCursor(usize);

impl VariableCursor {
    pub(super) fn take(&mut self) -> Variable {
        let slot = Variable(self.0);
        self.0 += 1;
        slot
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Variables(Vec<u32>);
impl Variables {
    pub(super) fn cursor(&self) -> VariableCursor {
        VariableCursor(self.0.len())
    }

    pub(super) fn declare(&mut self, initial: u32) -> Variable {
        let id = Variable(self.0.len());
        self.0.push(initial);
        id
    }

    pub(super) fn read(&self, id: Variable) -> u32 {
        self.0[id.0]
    }
    pub(super) fn set(&mut self, id: Variable, value: u32) {
        self.0[id.0] = value;
    }

    pub(super) fn add(&mut self, id: Variable, amount: u32) {
        let n = &mut self.0[id.0];
        *n = n.saturating_add(amount);
    }
    /// 只在从 1 减到 0 的这次返回 true。
    pub(super) fn tick(&mut self, id: Variable) -> bool {
        let n = &mut self.0[id.0];
        if *n == 0 {
            return false;
        }
        *n = n.saturating_sub(1);
        *n == 0
    }
    /// 到达周期的次数和新余数。预览阶段保留旧值。
    pub(super) fn groups(&self, id: Variable, delta: u32, period: u8) -> (u32, u32) {
        let n = u64::from(self.read(id)) + u64::from(delta);
        let step = u64::from(period);
        ((n / step) as u32, (n % step) as u32)
    }
}
