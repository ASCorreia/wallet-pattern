use {
    anchor_lang::{
        Id, InstructionData, ToAccountMetas,
        solana_program::{
            instruction::Instruction,
            rent::Rent,
            system_instruction,
        },
        system_program::ID as SYSTEM_PROGRAM_ID,
    },
    anchor_spl::{
        associated_token::{
            spl_associated_token_account,
            get_associated_token_address_with_program_id,
        },
        token_2022::{Token2022, spl_token_2022},
    },
    litesvm::LiteSVM,
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_pubkey::Pubkey,
    solana_signer::Signer,
    solana_transaction::versioned::VersionedTransaction,
    spl_token_2022::extension::ExtensionType,
};

pub fn setup() -> (LiteSVM, Keypair, Pubkey) {
    let program_id = wallet_pattern::id();
    let mut svm = LiteSVM::new();
    let bytes = include_bytes!("../../../../target/deploy/wallet_pattern.so");
    svm.add_program(program_id, bytes).unwrap();

    let admin = load_admin_keypair();
    svm.airdrop(&admin.pubkey(), 10_000_000_000).unwrap();

    (svm, admin, program_id)
}

fn load_admin_keypair() -> Keypair {
    let home = std::env::var("HOME").expect("HOME env var not set");
    let path = format!("{}/.config/solana/id.json", home);
    let data = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("Failed to read keypair file at {}", path));
    let bytes: Vec<u8> = serde_json::from_str(&data).expect("Invalid keypair JSON format");
    let secret: [u8; 32] = bytes[..32].try_into().expect("Keypair must have at least 32 bytes");
    Keypair::new_from_array(secret)
}

pub fn send_ix(svm: &mut LiteSVM, ix: Instruction, payer: &Keypair, signers: &[&Keypair]) {
    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&payer.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), signers).unwrap();
    let res = svm.send_transaction(tx);
    match &res {
        Ok(meta) => eprintln!("TX OK, logs: {:?}", meta.logs),
        Err(e) => eprintln!("TX ERR: {:?}", e),
    }
    res.unwrap();
}

pub fn send_ixs(svm: &mut LiteSVM, ixs: &[Instruction], payer: &Keypair, signers: &[&Keypair]) {
    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(ixs, Some(&payer.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), signers).unwrap();
    svm.send_transaction(tx).unwrap();
}

/// Creates a Token2022 mint with TransferHook, PermanentDelegate, and MetadataPointer extensions.
/// The mint authority, freeze authority, and extension authorities are all set to `authority_pda`.
pub fn create_token2022_mint(
    svm: &mut LiteSVM,
    payer: &Keypair,
    mint: &Keypair,
    authority_pda: &Pubkey,
    program_id: &Pubkey,
) {
    let extensions = [
        ExtensionType::TransferHook,
        ExtensionType::PermanentDelegate,
        ExtensionType::MetadataPointer,
    ];

    let space = ExtensionType::try_calculate_account_len::<spl_token_2022::state::Mint>(
        &extensions,
    ).unwrap();
    let rent = Rent::default().minimum_balance(space);

    let create_account_ix = system_instruction::create_account(
        &payer.pubkey(),
        &mint.pubkey(),
        rent,
        space as u64,
        &Token2022::id(),
    );

    let init_transfer_hook_ix = spl_token_2022::extension::transfer_hook::instruction::initialize(
        &Token2022::id(),
        &mint.pubkey(),
        Some(*authority_pda),
        Some(*program_id),
    ).unwrap();

    let init_permanent_delegate_ix = spl_token_2022::instruction::initialize_permanent_delegate(
        &Token2022::id(),
        &mint.pubkey(),
        authority_pda,
    ).unwrap();

    let init_metadata_pointer_ix =
        spl_token_2022::extension::metadata_pointer::instruction::initialize(
            &Token2022::id(),
            &mint.pubkey(),
            Some(*authority_pda),
            Some(mint.pubkey()),
        ).unwrap();

    let init_mint_ix = spl_token_2022::instruction::initialize_mint2(
        &Token2022::id(),
        &mint.pubkey(),
        authority_pda,
        Some(authority_pda),
        wallet_pattern::DECIMALS,
    ).unwrap();

    send_ixs(
        svm,
        &[
            create_account_ix,
            init_transfer_hook_ix,
            init_permanent_delegate_ix,
            init_metadata_pointer_ix,
            init_mint_ix,
        ],
        payer,
        &[payer, mint],
    );
}

/// Creates the Token2022 mint (client-side) and then calls the program's `initialize` instruction
/// to set up the authority PDA account.
pub fn initialize_program(
    svm: &mut LiteSVM,
    admin: &Keypair,
    mint: &Keypair,
    authority: &Pubkey,
    program_id: &Pubkey,
) -> Pubkey {
    let authority_account = Pubkey::find_program_address(
        &[b"authority", mint.pubkey().as_ref()],
        program_id,
    ).0;

    create_token2022_mint(svm, admin, mint, &authority_account, program_id);

    let ix = Instruction::new_with_bytes(
        *program_id,
        &wallet_pattern::instruction::Initialize {}.data(),
        wallet_pattern::accounts::Initialize {
            admin: admin.pubkey(),
            authority: *authority,
            authority_account,
            mint: mint.pubkey(),
            system_program: SYSTEM_PROGRAM_ID,
            token_program: Token2022::id(),
        }.to_account_metas(None),
    );

    send_ix(svm, ix, admin, &[admin]);

    authority_account
}

pub fn create_ata(svm: &mut LiteSVM, payer: &Keypair, wallet: &Pubkey, mint: &Pubkey) -> Pubkey {
    let ata = get_associated_token_address_with_program_id(wallet, mint, &Token2022::id());
    let ix = spl_associated_token_account::instruction::create_associated_token_account(
        &payer.pubkey(),
        wallet,
        mint,
        &Token2022::id(),
    );
    send_ix(svm, ix, payer, &[payer]);
    ata
}

/// PDA injected by `#[event_cpi]`. Required as an extra account on every
/// instruction whose `Accounts` struct is annotated with `#[event_cpi]`.
pub fn event_authority_pda(program_id: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[b"__event_authority"], program_id).0
}

/// Reads the SPL Token-2022 account at `token_account` and returns its `amount` field.
pub fn token_account_amount(svm: &LiteSVM, token_account: &Pubkey) -> u64 {
    let acc = svm.get_account(token_account).expect("Token account should exist");
    let state = spl_token_2022::extension::StateWithExtensions::<spl_token_2022::state::Account>::unpack(&acc.data)
        .expect("Failed to unpack token account");
    state.base.amount
}
