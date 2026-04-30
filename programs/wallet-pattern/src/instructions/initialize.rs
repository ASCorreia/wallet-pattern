/**
 * Initialize the authority account.
 * Accounts:
 * - admin: The admin of the program.
 * - authority: The authority of the program.
 * - authority_account: The authority account.
 * - mint: The mint of the token.
 * - system_program: The system program.
 * - token_program: The token program.
 * 
 * This instruction initializes the authority account.
 * The admin must sign the transaction to initialize the authority account.
 * The mint account will be checked agains the needed extensions and the authority account.
 * The authority of the extensions and the mint authority must be authority_account.
 */

use std::str::FromStr;

use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenInterface};

use crate::{Authority, DECIMALS, SEED};

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(
        mut,
        address = Pubkey::from_str("AHYic562KhgtAEkb1rSesqS87dFYRcfXb4WwWus3Zc9C").unwrap(), // Ensures that only a specific admin can initialize the authority account.
    )] 
    pub admin: Signer<'info>,
    /// CHECK: Stored as the designated authority in the PDA; no on-chain validation needed.
    pub authority: UncheckedAccount<'info>,
    #[account(
        init,
        payer = admin,
        seeds = [SEED.as_bytes(), mint.key().as_ref()],
        bump,
        space = Authority::INIT_SPACE,
    )]
    pub authority_account: Account<'info, Authority>,
    #[account(
        // Checks the mint account agains the needed extensions and the authority account.
        mint::decimals = DECIMALS,
        mint::authority = authority_account,
        mint::freeze_authority = authority_account,
        extensions::transfer_hook::authority = authority_account,
        extensions::transfer_hook::program_id = crate::id(),
        extensions::permanent_delegate::delegate = authority_account,
        extensions::metadata_pointer::authority = authority_account,
        extensions::metadata_pointer::metadata_address = mint.key(),
    )]
    pub mint: InterfaceAccount<'info, Mint>,
    pub system_program: Program<'info, System>,
    pub token_program: Interface<'info, TokenInterface>,
}

impl<'info> Initialize<'info> {
    pub fn handler(&mut self, bumps: InitializeBumps) -> Result<()> {
        
        // Set the authority for the authority account.
        self.authority_account.set_inner(
            Authority {
                authority: self.authority.key(),
                bump: bumps.authority_account,
            }
        );
        
        Ok(())
    }
}
