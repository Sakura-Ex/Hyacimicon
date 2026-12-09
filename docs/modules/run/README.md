# 对局内存状态

`RunState::empty(Layout)` 创建空局面。调用方提供货位、上阵区、备战区和晶矿种类的槽数。根模块维护金币和整局血量，并导出接口使用的值类型。四个内部模块分别实现 `RunState` 上的相关方法。

| 模块 | 状态与接口 |
| --- | --- |
| `unit` | `insert_unit` 分配本局稳定的实例 ID，`unit`、`unit_mut` 访问单个角色，`unit_slots` 遍历。清空站位并收回装备后可调用 `remove_unit`，离场角色留下空槽。 |
| `shop` | `set_shop_progress` 写入等级和经验，`set_offer` 写入单个货位，`offers` 顺序读取货架。 |
| `board` | `field`、`bench` 读取站位，`set_position` 放置或清空角色，`swap_positions` 交换两个格子，可跨区使用。 |
| `items` | `equipment` 读取装备，`add_equipment` 添加实例，`set_equipment_location` 和 `remove_equipment` 使用装备切片下标。删除后后续下标前移，实例 ID 保持稳定。`crystals` 和 `set_crystals` 按种类读取与设置数量。 |

站位和装备引用使用同一局面的角色实例 ID。调用方提供有效槽位和唯一的装备实例 ID。调试构建会核对角色占位、装备归属与 ID 约定。运行 `cargo test -p run-core --locked` 验证。
