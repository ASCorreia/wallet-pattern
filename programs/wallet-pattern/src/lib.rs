#![allow(deprecated)]

pub mod constants;
pub mod error;
pub mod instructions;
pub mod state;
pub mod events;

use anchor_lang::prelude::*;

pub use constants::*;
pub use instructions::*;
pub use state::*;

declare_id!("EbAc9ZH5cqVD2UH8viBeWxd7qBAMWqUbL1H4Yuxd18pp");

#[program]
pub mod wallet_pattern {
    use crate::events::MintTokenEvent;

    use super::*;

    pub fn initialize(ctx: Context<Initialize>) -> Result<()> {
        ctx.accounts.handler(ctx.bumps)
    }

    pub fn mint_token(ctx: Context<MintToken>, amount: u64) -> Result<()> {
        ctx.accounts.handler(amount)?;
        
        // Emit the CPI event
        emit_cpi!(MintTokenEvent {
            mint: ctx.accounts.mint.key(),
            amount,
            authority: ctx.accounts.authority.key(),
        });
        
        Ok(())
    }

    pub fn burn_token(ctx: Context<BurnToken>, amount: u64) -> Result<()> {
        ctx.accounts.handler(amount)
    }

    pub fn set_account_admin(ctx: Context<SetAccountAdmin>, new_authority: Pubkey) -> Result<()> {
        ctx.accounts.handler(new_authority)
    }
}
