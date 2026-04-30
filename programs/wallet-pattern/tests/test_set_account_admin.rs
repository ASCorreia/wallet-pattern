#[allow(dead_code)]
mod helpers;

use {
    anchor_lang::{
        Id, InstructionData, ToAccountMetas,
        solana_program::instruction::Instruction,
    },
    anchor_spl::token_2022::Token2022,
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_pubkey::Pubkey,
    solana_signer::Signer,
    solana_transaction::versioned::VersionedTransaction,
};

use helpers::{setup, initialize_program, create_ata, send_ix, token_account_amount, event_authority_pda};

/// Send `ix` signed by `signer` (also paying fees) and return the underlying SVM result.
fn send_signed(
    svm: &mut litesvm::LiteSVM,
    ix: Instruction,
    signer: &Keypair,
) -> litesvm::types::TransactionResult {
    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&signer.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[signer]).unwrap();
    svm.send_transaction(tx)
}

fn burn_ix(
    program_id: &Pubkey,
    authority: &Pubkey,
    authority_account: &Pubkey,
    mint: &Pubkey,
    token_account: &Pubkey,
    amount: u64,
) -> Instruction {
    Instruction::new_with_bytes(
        *program_id,
        &wallet_pattern::instruction::BurnToken { amount }.data(),
        wallet_pattern::accounts::BurnToken {
            authority: *authority,
            authority_account: *authority_account,
            mint: *mint,
            token_account: *token_account,
            token_program: Token2022::id(),
        }.to_account_metas(None),
    )
}

#[test]
fn test_set_account_admin_transfers_burn_authority() {
    let (mut svm, admin, program_id) = setup();
    let mint = Keypair::new();

    let old_authority = Keypair::new();
    svm.airdrop(&old_authority.pubkey(), 1_000_000_000).unwrap();

    initialize_program(&mut svm, &admin, &mint, &old_authority.pubkey(), &program_id);

    let token_account = create_ata(&mut svm, &admin, &admin.pubkey(), &mint.pubkey());

    let authority_account = Pubkey::find_program_address(
        &[b"authority", mint.pubkey().as_ref()],
        &program_id,
    ).0;

    let mint_amount = 10u64 * 10u64.pow(wallet_pattern::DECIMALS as u32);
    let mint_ix = Instruction::new_with_bytes(
        program_id,
        &wallet_pattern::instruction::MintToken { amount: mint_amount }.data(),
        wallet_pattern::accounts::MintToken {
            authority: old_authority.pubkey(),
            authority_account,
            mint: mint.pubkey(),
            token_account,
            token_program: Token2022::id(),
            event_authority: event_authority_pda(&program_id),
            program: program_id,
        }.to_account_metas(None),
    );
    send_ix(&mut svm, mint_ix, &old_authority, &[&old_authority]);
    assert_eq!(
        token_account_amount(&svm, &token_account),
        mint_amount,
        "Token account should hold 10 tokens after minting",
    );

    let new_authority = Keypair::new();
    svm.airdrop(&new_authority.pubkey(), 1_000_000_000).unwrap();

    let burn_amount = 5u64 * 10u64.pow(wallet_pattern::DECIMALS as u32);
    let unauthorized_burn = burn_ix(
        &program_id,
        &new_authority.pubkey(),
        &authority_account,
        &mint.pubkey(),
        &token_account,
        burn_amount,
    );
    let res = send_signed(&mut svm, unauthorized_burn, &new_authority);
    assert!(
        res.is_err(),
        "Burn before set_account_admin must fail: new_authority is not yet the admin",
    );
    assert_eq!(
        token_account_amount(&svm, &token_account),
        mint_amount,
        "Balance must remain 10 after rejected burn",
    );
    svm.expire_blockhash();

    let set_admin_ix = Instruction::new_with_bytes(
        program_id,
        &wallet_pattern::instruction::SetAccountAdmin { new_authority: new_authority.pubkey() }.data(),
        wallet_pattern::accounts::SetAccountAdmin {
            authority: old_authority.pubkey(),
            mint: mint.pubkey(),
            authority_account,
        }.to_account_metas(None),
    );
    send_ix(&mut svm, set_admin_ix, &old_authority, &[&old_authority]);

    let burn_with_new = burn_ix(
        &program_id,
        &new_authority.pubkey(),
        &authority_account,
        &mint.pubkey(),
        &token_account,
        burn_amount,
    );
    let res = send_signed(&mut svm, burn_with_new, &new_authority);
    assert!(
        res.is_ok(),
        "Burn with the new authority should succeed: {:?}",
        res.err(),
    );
    assert_eq!(
        token_account_amount(&svm, &token_account),
        mint_amount - burn_amount,
        "Balance should drop to 5 after burning 5 with new authority",
    );

    let burn_with_old = burn_ix(
        &program_id,
        &old_authority.pubkey(),
        &authority_account,
        &mint.pubkey(),
        &token_account,
        burn_amount,
    );
    let res = send_signed(&mut svm, burn_with_old, &old_authority);
    assert!(
        res.is_err(),
        "Burn with the old (revoked) authority must fail",
    );
    assert_eq!(
        token_account_amount(&svm, &token_account),
        mint_amount - burn_amount,
        "Balance must remain 5 after the old authority's rejected burn",
    );
}
