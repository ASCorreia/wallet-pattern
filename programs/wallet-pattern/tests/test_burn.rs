#[allow(dead_code)]
mod helpers;

use {
    anchor_lang::{
        Id, InstructionData, ToAccountMetas,
        solana_program::instruction::Instruction,
    },
    anchor_spl::token_2022::{Token2022, spl_token_2022},
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_pubkey::Pubkey,
    solana_signer::Signer,
    solana_transaction::versioned::VersionedTransaction,
};

use helpers::{setup, initialize_program, create_ata, send_ix, token_account_amount, event_authority_pda};

#[test]
fn test_burn_token() {
    let (mut svm, admin, program_id) = setup();
    let mint = Keypair::new();
    let authority = Keypair::new();
    svm.airdrop(&authority.pubkey(), 1_000_000_000).unwrap();

    initialize_program(&mut svm, &admin, &mint, &authority.pubkey(), &program_id);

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
            authority: authority.pubkey(),
            authority_account,
            mint: mint.pubkey(),
            token_account,
            token_program: Token2022::id(),
            event_authority: event_authority_pda(&program_id),
            program: program_id,
        }.to_account_metas(None),
    );
    send_ix(&mut svm, mint_ix, &authority, &[&authority]);

    let balance_after_mint = token_account_amount(&svm, &token_account);
    assert_eq!(
        balance_after_mint, mint_amount,
        "Token account should hold 10 tokens after minting",
    );

    let burn_amount = 5u64 * 10u64.pow(wallet_pattern::DECIMALS as u32);
    let burn_ix = Instruction::new_with_bytes(
        program_id,
        &wallet_pattern::instruction::BurnToken { amount: burn_amount }.data(),
        wallet_pattern::accounts::BurnToken {
            authority: authority.pubkey(),
            authority_account,
            mint: mint.pubkey(),
            token_account,
            token_program: Token2022::id(),
        }.to_account_metas(None),
    );

    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[burn_ix], Some(&authority.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(
        VersionedMessage::Legacy(msg), &[&authority],
    ).unwrap();

    let res = svm.send_transaction(tx);
    assert!(res.is_ok(), "Burning should succeed: {:?}", res.err());

    let balance_after_burn = token_account_amount(&svm, &token_account);
    assert_eq!(
        balance_after_burn,
        mint_amount - burn_amount,
        "Token account should hold 5 tokens after burning 5 of 10",
    );
}

#[test]
fn test_burn_without_permanent_delegate_fails() {
    let (mut svm, admin, program_id) = setup();
    let mint = Keypair::new();
    let authority = Keypair::new();
    svm.airdrop(&authority.pubkey(), 1_000_000_000).unwrap();

    initialize_program(&mut svm, &admin, &mint, &authority.pubkey(), &program_id);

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
            authority: authority.pubkey(),
            authority_account,
            mint: mint.pubkey(),
            token_account,
            token_program: Token2022::id(),
            event_authority: event_authority_pda(&program_id),
            program: program_id,
        }.to_account_metas(None),
    );
    send_ix(&mut svm, mint_ix, &authority, &[&authority]);

    assert_eq!(
        token_account_amount(&svm, &token_account),
        mint_amount,
        "Token account should hold 10 tokens after minting",
    );

    let intruder = Keypair::new();
    svm.airdrop(&intruder.pubkey(), 1_000_000_000).unwrap();

    let burn_amount = 5u64 * 10u64.pow(wallet_pattern::DECIMALS as u32);
    let bad_burn_ix = spl_token_2022::instruction::burn_checked(
        &Token2022::id(),
        &token_account,
        &mint.pubkey(),
        &intruder.pubkey(),
        &[],
        burn_amount,
        wallet_pattern::DECIMALS,
    ).unwrap();

    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[bad_burn_ix], Some(&intruder.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(
        VersionedMessage::Legacy(msg), &[&intruder],
    ).unwrap();

    let res = svm.send_transaction(tx);
    assert!(
        res.is_err(),
        "Burning without going through the permanent delegate should fail",
    );

    assert_eq!(
        token_account_amount(&svm, &token_account),
        mint_amount,
        "Balance must remain unchanged after a rejected burn",
    );
}
