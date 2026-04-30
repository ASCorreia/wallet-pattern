/*
 * Mint a token to a token account.
 * Accounts:
 * - authority: The authority to mint the token.
 * - authority_account: The authority account.
 * - mint: The mint of the token.
 * - token_account: The token account to mint the token to.
 * - token_program: The token program.
 * 
 * The authority must be the same as the authority in the authority account.
 * This intruction will fail if the authority is not the same as the authority in the authority account.
 * The current authority must sign the transaction to mint the token.
 */

use anchor_lang::prelude::*;
use anchor_spl::{token_2022::{MintTo, mint_to}, token_interface::{Mint, TokenAccount, TokenInterface}};

use crate::{Authority, SEED, error::ErrorCode};

#[event_cpi] // attribute macro that allows the instruction to emit a CPI event
#[derive(Accounts)]
pub struct MintToken<'info> {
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

impl<'info> MintToken<'info> {
    pub fn handler(&mut self, amount: u64) -> Result<()> {
        // Check if the mint authority is the same as the authority in the authority account.
        require!(self.mint.mint_authority.unwrap() == self.authority_account.key(), ErrorCode::InvalidAuthority);

        // Check if the authority is the same as the authority in the authority account.
        require!(self.authority_account.authority == self.authority.key(), ErrorCode::InvalidAuthority);

        // Get the needed seeds for the CPI.
        let bump = [self.authority_account.bump];
        let mint_key = self.mint.key();
        let signer_seeds: &[&[&[u8]]] = &[&[SEED.as_bytes(), &mint_key.as_ref(), &bump]];

        // Create the CPI accounts.
        let cpi_accounts = MintTo {
            mint: self.mint.to_account_info()   ,
            to: self.token_account.to_account_info(),
            authority: self.authority_account.to_account_info(),
        };

        // Create the CPI context.
        let cpi_ctx = CpiContext::new_with_signer(self.token_program.key(), cpi_accounts, &signer_seeds);

        // Mint the token to the token account.
        mint_to(cpi_ctx, amount)?;
        
        Ok(())
    }
}