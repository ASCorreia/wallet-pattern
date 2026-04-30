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

use helpers::{setup, initialize_program, create_ata, event_authority_pda};

#[test]
fn test_mint_token() {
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

    let amount = 1_000_000u64;
    let ix = Instruction::new_with_bytes(
        program_id,
        &wallet_pattern::instruction::MintToken { amount }.data(),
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

    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&authority.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(
        VersionedMessage::Legacy(msg), &[&authority],
    ).unwrap();

    let res = svm.send_transaction(tx);
    assert!(res.is_ok(), "Minting should succeed: {:?}", res.err());
}

#[test]
fn test_mint_invalid_authority() {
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

    let wrong_authority = Keypair::new();
    svm.airdrop(&wrong_authority.pubkey(), 1_000_000_000).unwrap();

    let amount = 1_000_000u64;
    let ix = Instruction::new_with_bytes(
        program_id,
        &wallet_pattern::instruction::MintToken { amount }.data(),
        wallet_pattern::accounts::MintToken {
            authority: wrong_authority.pubkey(),
            authority_account,
            mint: mint.pubkey(),
            token_account,
            token_program: Token2022::id(),
            event_authority: event_authority_pda(&program_id),
            program: program_id,
        }.to_account_metas(None),
    );

    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&wrong_authority.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(
        VersionedMessage::Legacy(msg), &[&wrong_authority],
    ).unwrap();

    let res = svm.send_transaction(tx);
    assert!(res.is_err(), "Minting with wrong authority should fail");
}

#[test]
fn test_mint_zero_amount() {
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

    let ix = Instruction::new_with_bytes(
        program_id,
        &wallet_pattern::instruction::MintToken { amount: 0 }.data(),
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

    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&authority.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(
        VersionedMessage::Legacy(msg), &[&authority],
    ).unwrap();

    let res = svm.send_transaction(tx);
    assert!(res.is_ok(), "Minting zero tokens should succeed: {:?}", res.err());
}
