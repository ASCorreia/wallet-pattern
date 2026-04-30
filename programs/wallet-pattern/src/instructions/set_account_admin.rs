/**
 * Set a new authority for the authority account.
 * Accounts:
 * - authority: The authority to set the new authority for the authority account.
 * - mint: The mint of the token.
 * - authority_account: The authority account.
 * 
 * This instruction sets the new authority for the authority account.
 * The current authority must sign the transaction to set the new authority.
 */

use anchor_lang::prelude::*;
use anchor_spl::token_interface::Mint;

use crate::{Authority, SEED, error::ErrorCode};

#[derive(Accounts)]
pub struct SetAccountAdmin<'info> {
    pub authority: Signer<'info>,
    #[account(mut)]
    pub mint: InterfaceAccount<'info, Mint>,
    #[account(
        mut,
        seeds = [SEED.as_bytes(), mint.key().as_ref()],
        bump = authority_account.bump,
    )]
    pub authority_account: Account<'info, Authority>,
}

impl<'info> SetAccountAdmin<'info> {
    pub fn handler(&mut self, new_authority: Pubkey) -> Result<()> {
        // Check if the authority is the same as the authority in the authority account.
        require!(self.authority_account.authority == self.authority.key(), ErrorCode::InvalidAuthority);

        // Set the new authority for the authority account.
        self.authority_account.authority = new_authority;

        Ok(())
    }
}