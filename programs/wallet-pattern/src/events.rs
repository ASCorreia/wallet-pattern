use anchor_lang::prelude::*;

#[event]
pub struct MintTokenEvent {
    pub mint: Pubkey,
    pub amount: u64,
    pub authority: Pubkey,
}