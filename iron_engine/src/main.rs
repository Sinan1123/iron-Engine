mod engine;

use anyhow::Result;

fn main() -> Result<()> {
    engine::run(engine::EngineConfig::default())
}