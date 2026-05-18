use anchor_lang::prelude::*;

mod error;
mod instructions;
mod state;

pub use instructions::*;

declare_id!("ESgLMbcdgXrGEyw7nQNMhPwz5c5XhRpwPsQ8NQ192YCc");

#[program]
pub mod anchor_escrow {
    use super::*;

    pub fn make(ctx: Context<Make>, seed: u64, receive: u64, amount: u64) -> Result<()> {
        instructions::make::handler(ctx, seed, receive, amount)
    }

    pub fn take(ctx: Context<Take>) -> Result<()> {
        instructions::take::handler(ctx)
    }

    pub fn refund(ctx: Context<Refund>) -> Result<()> {
        instructions::refund::handler(ctx)
    }
}
