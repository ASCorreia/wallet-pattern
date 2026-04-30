use anchor_lang::prelude::*;

#[account]
pub struct Authority {
    pub authority: Pubkey,
    pub bump: u8,
}

impl Space for Authority {
    const INIT_SPACE: usize = 8 + 32 + 1;
}