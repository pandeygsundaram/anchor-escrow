use {
    anchor_lang::{solana_program::instruction::Instruction, InstructionData, ToAccountMetas},
    anchor_spl::{associated_token, token},
    litesvm::LiteSVM,
    solana_keypair::Keypair,
    solana_message::{Message, VersionedMessage},
    solana_pubkey::Pubkey,
    solana_signer::Signer,
    solana_transaction::versioned::VersionedTransaction,
};

// ── helpers ───────────────────────────────────────────────────────────────────

fn program_id() -> Pubkey { anchor_escrow::id() }

fn escrow_pda(maker: &Pubkey, seed: u64) -> (Pubkey, u8) {
    Pubkey::find_program_address(
        &[b"escrow", maker.as_ref(), &seed.to_le_bytes()],
        &program_id(),
    )
}

fn vault_ata(escrow: &Pubkey, mint: &Pubkey) -> Pubkey {
    associated_token::get_associated_token_address(escrow, mint)
}

fn ata(owner: &Pubkey, mint: &Pubkey) -> Pubkey {
    associated_token::get_associated_token_address(owner, mint)
}

fn dedup_signers<'a>(signers: &[&'a Keypair]) -> Vec<&'a Keypair> {
    let mut seen = std::collections::HashSet::new();
    signers.iter().copied().filter(|k| seen.insert(k.pubkey())).collect()
}

fn send_ok(svm: &mut LiteSVM, ix: Instruction, signers: &[&Keypair]) {
    let payer = signers[0].pubkey();
    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&payer), &blockhash);
    let unique = dedup_signers(signers);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &unique).unwrap();
    svm.send_transaction(tx).expect("transaction failed");
}

fn send_many_ok(svm: &mut LiteSVM, ixs: &[Instruction], signers: &[&Keypair]) {
    let payer = signers[0].pubkey();
    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(ixs, Some(&payer), &blockhash);
    let unique = dedup_signers(signers);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &unique).unwrap();
    svm.send_transaction(tx).expect("transaction failed");
}

fn create_mint(svm: &mut LiteSVM, payer: &Keypair, mint: &Keypair, authority: &Pubkey) {
    let rent = svm.minimum_balance_for_rent_exemption(82);
    let create_ix = anchor_lang::solana_program::system_instruction::create_account(
        &payer.pubkey(),
        &mint.pubkey(),
        rent,
        82,
        &token::spl_token::ID,
    );
    let init_ix = token::spl_token::instruction::initialize_mint(
        &token::spl_token::ID,
        &mint.pubkey(),
        authority,
        None,
        6,
    )
    .unwrap();
    send_many_ok(svm, &[create_ix, init_ix], &[payer, mint]);
}

fn create_ata(svm: &mut LiteSVM, payer: &Keypair, owner: &Pubkey, mint: &Pubkey) {
    let ix = anchor_spl::associated_token::spl_associated_token_account::instruction::create_associated_token_account(
        &payer.pubkey(),
        owner,
        mint,
        &token::spl_token::ID,
    );
    send_ok(svm, ix, &[payer]);
}

fn mint_to(svm: &mut LiteSVM, payer: &Keypair, mint: &Pubkey, dest: &Pubkey, authority: &Keypair, amount: u64) {
    let ix = token::spl_token::instruction::mint_to(
        &token::spl_token::ID,
        mint,
        dest,
        &authority.pubkey(),
        &[],
        amount,
    )
    .unwrap();
    send_ok(svm, ix, &[payer, authority]);
}

fn token_balance(svm: &LiteSVM, account: &Pubkey) -> u64 {
    let data = svm.get_account(account).map(|a| a.data).unwrap_or_default();
    // SPL token account: mint(32) + owner(32) + amount(8) starting at byte 64
    if data.len() < 72 { return 0; }
    u64::from_le_bytes(data[64..72].try_into().unwrap())
}

// ── fixture ───────────────────────────────────────────────────────────────────

struct F {
    svm: LiteSVM,
    maker: Keypair,
    taker: Keypair,
    mint_a: Keypair,
    mint_b: Keypair,
}

impl F {
    fn setup() -> Self {
        let mut svm = LiteSVM::new();
        svm.add_program(program_id(), include_bytes!("../../../target/deploy/anchor_escrow.so")).unwrap();

        let maker = Keypair::new();
        let taker = Keypair::new();
        let mint_a = Keypair::new();
        let mint_b = Keypair::new();

        svm.airdrop(&maker.pubkey(), 10_000_000_000).unwrap();
        svm.airdrop(&taker.pubkey(), 10_000_000_000).unwrap();

        create_mint(&mut svm, &maker, &mint_a, &maker.pubkey());
        create_mint(&mut svm, &maker, &mint_b, &maker.pubkey());

        create_ata(&mut svm, &maker, &maker.pubkey(), &mint_a.pubkey());
        create_ata(&mut svm, &maker, &maker.pubkey(), &mint_b.pubkey());
        create_ata(&mut svm, &taker, &taker.pubkey(), &mint_a.pubkey());
        create_ata(&mut svm, &taker, &taker.pubkey(), &mint_b.pubkey());

        mint_to(&mut svm, &maker, &mint_a.pubkey(), &ata(&maker.pubkey(), &mint_a.pubkey()), &maker, 1_000_000_000);
        mint_to(&mut svm, &maker, &mint_b.pubkey(), &ata(&taker.pubkey(), &mint_b.pubkey()), &maker, 1_000_000_000);

        Self { svm, maker, taker, mint_a, mint_b }
    }

    fn make_ix(&self, seed: u64, deposit: u64, receive: u64) -> Instruction {
        let (escrow, _) = escrow_pda(&self.maker.pubkey(), seed);
        Instruction::new_with_bytes(
            program_id(),
            &anchor_escrow::instruction::Make { seed, receive, amount: deposit }.data(),
            anchor_escrow::accounts::Make {
                maker: self.maker.pubkey(),
                escrow,
                mint_a: self.mint_a.pubkey(),
                mint_b: self.mint_b.pubkey(),
                maker_ata_a: ata(&self.maker.pubkey(), &self.mint_a.pubkey()),
                vault: vault_ata(&escrow, &self.mint_a.pubkey()),
                associated_token_program: associated_token::ID,
                token_program: token::spl_token::ID,
                system_program: anchor_lang::solana_program::system_program::id(),
            }
            .to_account_metas(None),
        )
    }

    fn take_ix(&self, seed: u64) -> Instruction {
        let (escrow, _) = escrow_pda(&self.maker.pubkey(), seed);
        Instruction::new_with_bytes(
            program_id(),
            &anchor_escrow::instruction::Take {}.data(),
            anchor_escrow::accounts::Take {
                taker: self.taker.pubkey(),
                maker: self.maker.pubkey(),
                escrow,
                mint_a: self.mint_a.pubkey(),
                mint_b: self.mint_b.pubkey(),
                vault: vault_ata(&escrow, &self.mint_a.pubkey()),
                taker_ata_a: ata(&self.taker.pubkey(), &self.mint_a.pubkey()),
                taker_ata_b: ata(&self.taker.pubkey(), &self.mint_b.pubkey()),
                maker_ata_b: ata(&self.maker.pubkey(), &self.mint_b.pubkey()),
                associated_token_program: associated_token::ID,
                token_program: token::spl_token::ID,
                system_program: anchor_lang::solana_program::system_program::id(),
            }
            .to_account_metas(None),
        )
    }

    fn refund_ix(&self, seed: u64) -> Instruction {
        let (escrow, _) = escrow_pda(&self.maker.pubkey(), seed);
        Instruction::new_with_bytes(
            program_id(),
            &anchor_escrow::instruction::Refund {}.data(),
            anchor_escrow::accounts::Refund {
                maker: self.maker.pubkey(),
                escrow,
                mint_a: self.mint_a.pubkey(),
                maker_ata_a: ata(&self.maker.pubkey(), &self.mint_a.pubkey()),
                vault: vault_ata(&escrow, &self.mint_a.pubkey()),
                associated_token_program: associated_token::ID,
                token_program: token::spl_token::ID,
                system_program: anchor_lang::solana_program::system_program::id(),
            }
            .to_account_metas(None),
        )
    }
}

// ── tests ─────────────────────────────────────────────────────────────────────

#[test]
fn test_make_deposits_tokens_into_vault() {
    let mut f = F::setup();
    let seed = 42u64;
    let deposit = 500_000_000u64;
    let receive = 300_000_000u64;

    let maker_ata_a = ata(&f.maker.pubkey(), &f.mint_a.pubkey());
    let before = token_balance(&f.svm, &maker_ata_a);
    let ix = f.make_ix(seed, deposit, receive);
    send_ok(&mut f.svm, ix, &[&f.maker]);
    let after = token_balance(&f.svm, &maker_ata_a);

    assert_eq!(before - after, deposit, "maker deposited exact amount");
    let (escrow, _) = escrow_pda(&f.maker.pubkey(), seed);
    let vault = vault_ata(&escrow, &f.mint_a.pubkey());
    assert_eq!(token_balance(&f.svm, &vault), deposit, "vault holds tokens");
}

#[test]
fn test_take_completes_swap() {
    let mut f = F::setup();
    let seed = 1u64;
    let deposit = 400_000_000u64;
    let receive = 200_000_000u64;

    let ix = f.make_ix(seed, deposit, receive);
    send_ok(&mut f.svm, ix, &[&f.maker]);

    let maker_ata_b = ata(&f.maker.pubkey(), &f.mint_b.pubkey());
    let taker_ata_a = ata(&f.taker.pubkey(), &f.mint_a.pubkey());
    let taker_ata_b = ata(&f.taker.pubkey(), &f.mint_b.pubkey());

    let maker_b_before = token_balance(&f.svm, &maker_ata_b);
    let taker_b_before = token_balance(&f.svm, &taker_ata_b);

    let ix = f.take_ix(seed);
    send_ok(&mut f.svm, ix, &[&f.taker]);

    assert_eq!(token_balance(&f.svm, &taker_ata_a), deposit, "taker got token A");
    assert_eq!(token_balance(&f.svm, &maker_ata_b) - maker_b_before, receive, "maker got token B");
    assert_eq!(taker_b_before - token_balance(&f.svm, &taker_ata_b), receive, "taker spent token B");

    let (escrow, _) = escrow_pda(&f.maker.pubkey(), seed);
    let vault = vault_ata(&escrow, &f.mint_a.pubkey());
    assert_eq!(token_balance(&f.svm, &vault), 0, "vault closed");
}

#[test]
fn test_refund_returns_tokens_to_maker() {
    let mut f = F::setup();
    let seed = 99u64;
    let deposit = 600_000_000u64;
    let maker_ata_a = ata(&f.maker.pubkey(), &f.mint_a.pubkey());

    let before = token_balance(&f.svm, &maker_ata_a);
    let ix = f.make_ix(seed, deposit, 100_000_000);
    send_ok(&mut f.svm, ix, &[&f.maker]);
    let ix = f.refund_ix(seed);
    send_ok(&mut f.svm, ix, &[&f.maker]);
    let after = token_balance(&f.svm, &maker_ata_a);

    assert_eq!(after, before, "maker got all token A back");
    let (escrow, _) = escrow_pda(&f.maker.pubkey(), seed);
    let vault = vault_ata(&escrow, &f.mint_a.pubkey());
    assert_eq!(token_balance(&f.svm, &vault), 0, "vault closed");
}

#[test]
fn test_make_rejects_zero_deposit() {
    let mut f = F::setup();
    let ix = f.make_ix(7, 0, 100_000_000);
    let blockhash = f.svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&f.maker.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[&f.maker]).unwrap();
    assert!(f.svm.send_transaction(tx).is_err(), "zero deposit must fail");
}

#[test]
fn test_make_rejects_zero_receive() {
    let mut f = F::setup();
    let ix = f.make_ix(8, 100_000_000, 0);
    let blockhash = f.svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&f.maker.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[&f.maker]).unwrap();
    assert!(f.svm.send_transaction(tx).is_err(), "zero receive must fail");
}
