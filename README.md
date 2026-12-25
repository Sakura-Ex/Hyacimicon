# Hyacimicon

English | [简体中文](README.zh-CN.md)

An open-source AI strategy research and assistance project for Currency Wars in Honkai: Star Rail, aimed at Windows players.

## Project goals

- Explore and evaluate team compositions, combat decisions, and economic strategies.
- Adapt strategy recommendations to each player's available characters and equipment.

## Status

| Module | Status |
| --- | --- |
| [Account generator](docs/modules/account-generation/account-generation.md) | Implemented in Rust. Uses bundled 4.7 data to generate offline sample accounts that flow directly into account configuration conversion. |
| [Account adapter and configuration conversion](docs/modules/account/README.md) | Implemented. Supports Reliquary Archiver v4 account import, trial configurations for unowned characters, progression floors, equipment mapping, and static-panel calculation. |
| [Shared Currency Wars rules](docs/modules/rules/README.md) | Implemented. Provides character rules, placement constraints, and shared input types. Verifiable without private data via `cargo test --locked -p currency-wars-rules`. |
| [Run environment](docs/modules/run/README.md) | Rust implementation of route progression, preparation, shops, investment environments and settlement using supplied battle results. [match-core](core/match) connects timed nodes to combat. |
| Operations decision engine | In design. The current priority is defining observations, legal actions, and evaluation for one stage. Model training is planned. |
| [Combat engine](docs/modules/battle-simulation/README.md) | Rust simulation for explicit scenarios, interactive decisions, session forks, replay and batch evaluation. The [character roster](docs/modules/battle-simulation/characters.md) covers entries 001–044, including base kits and Currency Wars variants. [match-core](core/match) connects the roster to run sessions. |
| Combat planner | Planned. Compares positioning, combat actions, and retries. |
| Team composition research | Planned. Searches team compositions and transitions. |
| Experiment evaluation | Planned. Replays runs and compares strategy results. |
| Windows player application | Planned. Presents recommendations and records player feedback. |

See the [documentation hub](docs/README.md) for project plans, design, and development guides (in Chinese).

## References and acknowledgements

| Repository | Use |
| --- | --- |
| [StarRailRes](https://github.com/Mar-7th/StarRailRes) | Game reference data |
| [TurnBasedGameData](https://github.com/DimbreathBot/TurnBasedGameData) | Game reference data |

## License

This project is licensed under the GNU General Public License version 3.0 only (`GPL-3.0-only`). See [LICENSE](LICENSE) for the full license text.

This is an independent community project and is not affiliated with or endorsed by HoYoverse. Game names and trademarks belong to their respective owners.
