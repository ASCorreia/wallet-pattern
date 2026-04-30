#[allow(dead_code)]
mod helpers;

use {
    anchor_lang::{
        Id, InstructionData, ToAccountMetas,
        solana_program::instruction::Instruction,
        system_program::ID as SYSTEM_PROGRAM_ID,
    },
    anchor_spl::token_2022::Token2022,
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_pubkey::Pubkey,
    solana_signer::Signer,
    solana_transaction::versioned::VersionedTransaction,
};

use helpers::{setup, initialize_program, create_token2022_mint};

#[test]
fn test_initialize() {
    let (mut svm, admin, program_id) = setup();
    let mint = Keypair::new();
    let authority = Keypair::new();

    let pda_from_helper = initialize_program(&mut svm, &admin, &mint, &authority.pubkey(), &program_id);

    let pda_from_test = Pubkey::find_program_address(
        &[b"authority", mint.pubkey().as_ref()],
        &program_id,
    ).0;

    eprintln!("PDA from helper: {}", pda_from_helper);
    eprintln!("PDA from test:   {}", pda_from_test);
    eprintln!("PDAs match: {}", pda_from_helper == pda_from_test);

    let acc_helper = svm.get_account(&pda_from_helper);
    let acc_test = svm.get_account(&pda_from_test);
    eprintln!("Account via helper PDA: {}", acc_helper.is_some());
    eprintln!("Account via test PDA: {}", acc_test.is_some());

    assert!(acc_helper.is_some(), "Authority account should exist (helper PDA)");
}

#[test]
fn test_initialize_wrong_admin() {
    let (mut svm, _admin, program_id) = setup();
    let mint = Keypair::new();

    let wrong_admin = Keypair::new();
    svm.airdrop(&wrong_admin.pubkey(), 10_000_000_000).unwrap();

    let authority_account = Pubkey::find_program_address(
        &[b"authority", mint.pubkey().as_ref()],
        &program_id,
    ).0;

    create_token2022_mint(&mut svm, &wrong_admin, &mint, &authority_account, &program_id);

    let ix = Instruction::new_with_bytes(
        program_id,
        &wallet_pattern::instruction::Initialize {}.data(),
        wallet_pattern::accounts::Initialize {
            admin: wrong_admin.pubkey(),
            authority: wrong_admin.pubkey(),
            authority_account,
            mint: mint.pubkey(),
            system_program: SYSTEM_PROGRAM_ID,
            token_program: Token2022::id(),
        }.to_account_metas(None),
    );

    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&wrong_admin.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(
        VersionedMessage::Legacy(msg), &[&wrong_admin],
    ).unwrap();

    let res = svm.send_transaction(tx);
    assert!(res.is_err(), "Initialize should fail with wrong admin address");
}

#[test]
fn test_initialize_duplicate() {
    let (mut svm, admin, program_id) = setup();
    let mint = Keypair::new();
    let authority = Keypair::new();

    initialize_program(&mut svm, &admin, &mint, &authority.pubkey(), &program_id);

    let authority_account = Pubkey::find_program_address(
        &[b"authority", mint.pubkey().as_ref()],
        &program_id,
    ).0;

    let ix = Instruction::new_with_bytes(
        program_id,
        &wallet_pattern::instruction::Initialize {}.data(),
        wallet_pattern::accounts::Initialize {
            admin: admin.pubkey(),
            authority: authority.pubkey(),
            authority_account,
            mint: mint.pubkey(),
            system_program: SYSTEM_PROGRAM_ID,
            token_program: Token2022::id(),
        }.to_account_metas(None),
    );

    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&admin.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(
        VersionedMessage::Legacy(msg), &[&admin],
    ).unwrap();

    let res = svm.send_transaction(tx);
    assert!(res.is_err(), "Double initialization should fail (PDA already exists)");
}
