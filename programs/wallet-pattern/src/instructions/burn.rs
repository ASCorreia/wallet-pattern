/**
 * Burn a token from a token account.
 * 
 * Accounts:
 * - authority: The authority to burn the token.
 * - authority_account: The authority account.
 * - mint: The mint of the token.
 * - token_account: The token account to burn the token from.
 * - token_program: The token program.
 * 
 * The authority must be the same as the authority in the authority account.
 * This intruction will fail if the authority is not the same as the authority in the authority account.
 * The current authority must sign the transaction to burn the token.
 */

use anchor_lang::prelude::*;
use anchor_spl::{token_interface::{Mint, TokenInterface, TokenAccount, BurnChecked, burn_checked}};

use crate::{Authority, SEED, error::ErrorCode};

#[derive(Accounts)]
pub struct BurnToken<'info> {
    pub authority: Signer<'info>,
    #[account(
        mut,
        seeds = [SEED.as_bytes(), mint.key().as_ref()],
        bump = authority_account.bump,
    )]
    pub authority_account: Account<'info, Authority>,
    #[account(mut)]
    pub mint: InterfaceAccount<'info, Mint>,
    #[account(mut)]
    pub token_account: InterfaceAccount<'info, TokenAccount>,
    pub token_program: Interface<'info, TokenInterface>,
}

impl<'info> BurnToken<'info> {
    pub fn handler(&mut self, amount: u64) -> Result<()> {
        // Check if the authority is the same as the authority in the authority account.
        require!(self.authority_account.authority == self.authority.key(), ErrorCode::InvalidAuthority);

        // Get the needed seeds for the CPI.
        let bump = [self.authority_account.bump];
        let mint_key = self.mint.key();
        let signer_seeds: &[&[&[u8]]] = &[&[SEED.as_bytes(), &mint_key.as_ref(), &bump]];

        // Create the CPI accounts.
        let cpi_accounts = BurnChecked {
            mint: self.mint.to_account_info()   ,
            from: self.token_account.to_account_info(),
            authority: self.authority_account.to_account_info(),
        };

        // Create the CPI context.
        let cpi_ctx = CpiContext::new_with_signer(self.token_program.key(), cpi_accounts, &signer_seeds);

        // Burn the token from the token account.
        burn_checked(cpi_ctx, amount, self.mint.decimals)?;
        
        Ok(())
    }
}